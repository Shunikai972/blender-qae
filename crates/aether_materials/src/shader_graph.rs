//! Procedural Shader Node Graph evaluator for `aether_materials` & `aether_render`.

use crate::{checker_3d, noise_3d, voronoi_f1_3d, PrincipledBsdf};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShaderPattern {
    ConstantColor { rgb: [f32; 3] },
    Noise { scale: f64, color_a: [f32; 3], color_b: [f32; 3] },
    Voronoi { scale: f64, color_a: [f32; 3], color_b: [f32; 3] },
    Checker { scale: f64, color_a: [f32; 3], color_b: [f32; 3] },
    ColorRamp { scale: f64, stops: Vec<(f32, [f32; 3])> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProceduralMaterial {
    pub bsdf: PrincipledBsdf,
    pub albedo_node: ShaderPattern,
    pub roughness_scale: Option<f64>,
}

impl ProceduralMaterial {
    pub fn evaluate_at(&self, world_pos: Vec3) -> PrincipledBsdf {
        let mut out = self.bsdf.clone();
        out.base_color = eval_pattern(&self.albedo_node, world_pos);
        if let Some(sc) = self.roughness_scale {
            out.roughness = noise_3d(world_pos, sc).clamp(0.05, 1.0) as f32;
        }
        out
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u]
}

fn eval_pattern(pat: &ShaderPattern, p: Vec3) -> [f32; 3] {
    match pat {
        ShaderPattern::ConstantColor { rgb } => *rgb,
        ShaderPattern::Noise { scale, color_a, color_b } => lerp3(*color_a, *color_b, noise_3d(p, *scale) as f32),
        ShaderPattern::Voronoi { scale, color_a, color_b } => lerp3(*color_a, *color_b, voronoi_f1_3d(p, *scale) as f32),
        ShaderPattern::Checker { scale, color_a, color_b } => lerp3(*color_a, *color_b, checker_3d(p, *scale) as f32),
        ShaderPattern::ColorRamp { scale, stops } => {
            if stops.is_empty() { return [0.8, 0.8, 0.8]; }
            let t = noise_3d(p, *scale) as f32;
            if t <= stops[0].0 { return stops[0].1; }
            for w in stops.windows(2) {
                if t >= w[0].0 && t <= w[1].0 {
                    let span = (w[1].0 - w[0].0).max(1e-6);
                    return lerp3(w[0].1, w[1].1, (t - w[0].0) / span);
                }
            }
            stops.last().unwrap().1
        }
    }
}

/// Multi-link procedural `ShaderNodeTree` DAG evaluator (models `ShaderNode*` graphs).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShaderNodeKind {
    TexCoordObject,
    Mapping { offset: [f64; 3], scale: [f64; 3] },
    TexNoise { scale: f64 },
    TexVoronoi { scale: f64 },
    TexChecker { scale: f64 },
    ColorRamp { stops: Vec<(f32, [f32; 3])> },
    MixColor { factor: f32, a: [f32; 3], b: [f32; 3] },
    PrincipledBsdf { metallic: f32, roughness: f32, emission_strength: f32 },
    TexWave { scale: f64, distortion: f64 },
    TexGradient,
    TexBrick { scale: f64, mortar_size: f64, color1: [f32; 3], color2: [f32; 3], mortar_color: [f32; 3] },
    TexWhiteNoise,
    MathAdd { constant: f32 },
    MathMultiply { constant: f32 },
    MathClamp { min: f32, max: f32 },
    MapRange { from_min: f32, from_max: f32, to_min: f32, to_max: f32 },
    Invert,
    HueSaturation { hue_shift: f32, sat: f32, val: f32 },
    BrightContrast { bright: f32, contrast: f32 },
    Gamma { gamma: f32 },
    CombineColor { r: f32, g: f32, b: f32 },
    Emission { color: [f32; 3], strength: f32 },
    RgbConstant { rgb: [f32; 3] },
    Blackbody { temperature_k: f32 },
    MathSubtract { constant: f32 },
    MathDivide { constant: f32 },
    MathPower { exponent: f32 },
    MathSine,
    MathCosine,
    MathAbs,
    MathModulo { divisor: f32 },
    SeparateColor { channel: usize },
    MixFloat { factor: f32, a: f32, b: f32 },
    Fresnel { ior: f32 },
    Wavelength { nm: f32 },
    ValueFloat { value: f32 },
    MathMin { constant: f32 },
    MathMax { constant: f32 },
    MathFloor,
    MathCeil,
    MathRound,
    MathSqrt,
    MathLog,
    MathExp,
    MathNegate,
    MathSmoothstep { edge0: f32, edge1: f32 },
    SeparateXyz { axis: usize },
    CombineXyz { x: f32, y: f32, z: f32 },
    RgbToBw,
    LayerWeight { blend: f32 },
    Squeeze { width: f32, center: f32 },
    MathFract,
    MathSign,
    MathAtan2,
    MathTan,
    MathDegrees,
    MathRadians,
    MathSnap { increment: f32 },
    MathPingPong { scale: f32 },
    TexGabor { scale: f64, orientation: f64 },
    TexMagic { scale: f64, depth: u32 },
    TexSky { elevation_rad: f32 },
    TexEnvironment { exposure: f32 },
    TexImage { tint: [f32; 3] },
    TexIes { strength: f32 },
    BsdfDiffuse { roughness: f32 },
    BsdfGlass { ior: f32, roughness: f32 },
    BsdfMetallic { metallic: f32, roughness: f32 },
    BsdfRefraction { ior: f32 },
    BsdfTranslucent { color: [f32; 3] },
    BsdfTransparent,
    BsdfSheen { roughness: f32 },
    BsdfToon { size: f32 },
    BsdfAnisotropic { anisotropy: f32 },
    BsdfHair { offset: f32 },
    SubsurfaceScattering { radius: f32 },
    Holdout,
    Background { strength: f32 },
    AddShader,
    MixShader { factor: f32 },
    VolumeAbsorption { density: f32 },
    VolumeScatter { density: f32, anisotropy: f32 },
    VolumePrincipled { density: f32 },
    AmbientOcclusion { distance: f32 },
    BevelNormal { radius: f32 },
    Bump { strength: f32 },
    NormalMap { strength: f32 },
    Displacement { scale: f32 },
    VectorDisplacement { scale: f32 },
    VectorMathDot,
    VectorMathCross,
    VectorMathNormalize,
    VectorMathLength,
    VectorRotate { angle_rad: f32 },
    VectorTransform,
    RadialTiling { sides: f32 },
    LightFalloff { smooth: f32 },
    UvMap,
    VertexColor { color: [f32; 3] },
    Wireframe { size: f32 },
    Raycast { distance: f32, only_local: bool },
    /// Cycles `ShaderNodeCameraData` (`svm/camera.h:14-35`).
    CameraData,
    /// Cycles `ShaderNodeNewGeometry` (`svm/geometry.h:20-85`).
    NewGeometry,
    /// Cycles `ShaderNodeLightPath` (`svm/light_path.h:14-106`).
    LightPath,
    /// Cycles `ShaderNodeObjectInfo` (`svm/geometry.h:89-125`).
    ObjectInfo,
    /// Cycles `ShaderNodeNormal` (`svm/normal.h:12-27`).
    NormalVec { direction: [f32; 3] },
    /// Cycles `ShaderNodeFloatCurve` (`svm/ramp.h:136-154`).
    FloatCurve { min_x: f32, max_x: f32, extrapolate: bool, table: Vec<f32> },
    /// Cycles `ShaderNodeRGBCurve` (`svm/ramp.h:114-134`, `mapR(mapI(t))`).
    RgbCurve { min_x: f32, max_x: f32, extrapolate: bool, table: Vec<[f32; 3]> },
    /// Cycles `ShaderNodeVectorCurve` (`svm/ramp.h:114-134`, non-premul).
    VectorCurve { min_x: f32, max_x: f32, extrapolate: bool, table: Vec<[f32; 3]> },
    /// Cycles `ShaderNodeTangent` (`svm/tex_coord.h:344-417`).
    Tangent { radial: bool, axis: usize },
    /// Cycles `ShaderNodeHairInfo` (`svm/geometry.h:191-222`; zeros on triangle meshes).
    HairInfo,
    /// Cycles `ShaderNodePointInfo` (`svm/geometry.h:229-245`; zeros on triangle meshes).
    PointInfo,
    /// Cycles `ShaderNodeVolumeInfo` (zeros outside volume domains).
    VolumeInfo,
    /// Cycles `ShaderNodeParticleInfo` (zeros on non-particle meshes).
    ParticleInfo,
    /// Cycles `ShaderNodeBsdfRayPortal` (`closure/bsdf_ray_portal.h:22-58`).
    BsdfRayPortal { color: [f32; 3] },
    /// Cycles `ShaderNodeVolumeCoefficients` (`svm/closure.h:1254-1298`).
    VolumeCoefficients { scatter: [f32; 3], absorption: [f32; 3], emission: [f32; 3], anisotropy: f32 },
    /// EEVEE `ShaderNodeEeveeSpecular` (no Cycles SVM op; dielectric + coat surface fallback).
    EeveeSpecular { base_color: [f32; 3], specular: [f32; 3], roughness: f32 },
    /// Cycles `ShaderNodeAttribute` (`svm/attribute.h:93-155`).
    Attribute { name: String, domain: String },
    /// Cycles/EEVEE `ShaderNodeVertexColor` with real `mesh.vertex_colors` lookup, active fallback, and alpha.
    VertexColorAttr { layer_name: String, fallback: [f32; 3] },
    /// `ShaderNodeGroup` placeholder flattened by `flatten_shader_node_groups*`.
    Group { group_name: String },
    /// `ShaderNodeCustomGroup` placeholder (subclass of `ShaderNodeGroup`) flattened by `flatten_shader_node_groups*`.
    CustomGroup { group_name: String },
    /// Cycles `ShaderNodeOutputAOV` (`svm/aov.h:14-61`).
    OutputAov { name: String, is_color: bool },
    /// Cycles `ShaderNodeOutputLight` (`node_shader_output_light.cc:11-30`).
    OutputLight,
    /// Freestyle `ShaderNodeOutputLineStyle` (`BlenderStrokeRenderer.cpp:335-398`).
    OutputLineStyle { color: [f32; 3], color_fac: f32, alpha: f32, alpha_fac: f32, blend_type: u32, use_clamp: bool },
    /// OSL `ShaderNodeScript` (fail-closed: `oslc` / `liboslexec.dll` absent in this environment).
    Script { name: String },
    /// EEVEE `ShaderNodeShaderToRGB` (`gpu_shader_material_shader_to_rgba.glsl:6-14`).
    ShaderToRgb,
    /// Freestyle `ShaderNodeUVAlongStroke` (`BlenderStrokeRenderer.cpp:400-425`).
    UvAlongStroke { use_tips: bool },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderNode {
    pub id: String,
    pub kind: ShaderNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderLink {
    pub from: String,
    pub to: String,
    pub to_socket: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShaderNodeTree {
    pub name: String,
    pub nodes: Vec<ShaderNode>,
    pub links: Vec<ShaderLink>,
    pub output_node: Option<String>,
}

impl ShaderNodeTree {
    /// Evaluate the linked shader tree at `world_pos` and return a resolved `PrincipledBsdf`.
    pub fn evaluate_at(&self, world_pos: Vec3) -> PrincipledBsdf {
        let mut p_cur = world_pos;
        let mut scalars = std::collections::BTreeMap::<String, f32>::new();
        let mut colors = std::collections::BTreeMap::<String, [f32; 3]>::new();
        let mut bsdf = PrincipledBsdf::default();

        // Single-pass dependency-order evaluation bounded to `nodes.len()` sweeps (safe against cycles).
        let mut done = std::collections::BTreeSet::<String>::new();
        for _ in 0..self.nodes.len() {
            let mut progressed = false;
            for node in &self.nodes {
                if done.contains(&node.id) { continue; }
                let deps_ready = self.links.iter().filter(|l| l.to == node.id).all(|l| done.contains(&l.from));
                if !deps_ready { continue; }
                match &node.kind {
                    ShaderNodeKind::TexCoordObject => { p_cur = world_pos; }
                    ShaderNodeKind::Mapping { offset, scale } => {
                        p_cur = Vec3::new(
                            p_cur.x * scale[0] + offset[0],
                            p_cur.y * scale[1] + offset[1],
                            p_cur.z * scale[2] + offset[2],
                        );
                    }
                    ShaderNodeKind::TexNoise { scale } => {
                        scalars.insert(node.id.clone(), noise_3d(p_cur, *scale) as f32);
                    }
                    ShaderNodeKind::TexVoronoi { scale } => {
                        scalars.insert(node.id.clone(), voronoi_f1_3d(p_cur, *scale).clamp(0.0, 1.0) as f32);
                    }
                    ShaderNodeKind::TexChecker { scale } => {
                        scalars.insert(node.id.clone(), checker_3d(p_cur, *scale) as f32);
                    }
                    ShaderNodeKind::ColorRamp { stops } => {
                        let t = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Fac")
                            .and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.5);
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
                        colors.insert(node.id.clone(), col);
                    }
                    ShaderNodeKind::MixColor { factor, a, b } => {
                        let f = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Factor")
                            .and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*factor);
                        let ca = self.links.iter().find(|l| l.to == node.id && l.to_socket == "A")
                            .and_then(|l| colors.get(&l.from).copied()).unwrap_or(*a);
                        let cb = self.links.iter().find(|l| l.to == node.id && l.to_socket == "B")
                            .and_then(|l| colors.get(&l.from).copied()).unwrap_or(*b);
                        colors.insert(node.id.clone(), lerp3(ca, cb, f));
                    }
                    ShaderNodeKind::PrincipledBsdf { metallic, roughness, emission_strength } => {
                        bsdf.metallic = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Metallic")
                            .and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*metallic);
                        bsdf.roughness = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Roughness")
                            .and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*roughness);
                        bsdf.emission_strength = *emission_strength;
                        if let Some(c) = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Base Color")
                            .and_then(|l| colors.get(&l.from).copied())
                        {
                            bsdf.base_color = c;
                        }
                    }
                    ShaderNodeKind::TexWave { scale, distortion } => {
                        let n = noise_3d(p_cur, *scale) * distortion;
                        let v = (0.5 + 0.5 * (p_cur.x * scale * std::f64::consts::PI + n).sin()) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v]);
                    }
                    ShaderNodeKind::TexGradient => {
                        let v = p_cur.x.clamp(0.0, 1.0) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v]);
                    }
                    ShaderNodeKind::TexBrick { scale, mortar_size, color1, color2, mortar_color } => {
                        let row = (p_cur.y * scale).floor();
                        let fx = (p_cur.x * scale + if (row as i64) & 1 == 1 { 0.5 } else { 0.0 }).rem_euclid(1.0);
                        let fy = (p_cur.y * scale).rem_euclid(1.0);
                        let ms = mortar_size.clamp(0.0, 0.45);
                        let col = if fx < ms || fy < ms { *mortar_color } else if ((p_cur.x * scale).floor() as i64 + row as i64) & 1 == 0 { *color1 } else { *color2 };
                        colors.insert(node.id.clone(), col);
                    }
                    ShaderNodeKind::TexWhiteNoise => {
                        let h = ((p_cur.x * 12.9898 + p_cur.y * 78.233 + p_cur.z * 37.719).sin() * 43758.5453).fract().abs() as f32;
                        scalars.insert(node.id.clone(), h);
                        colors.insert(node.id.clone(), [h, h, h]);
                    }
                    ShaderNodeKind::MathAdd { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a + b);
                    }
                    ShaderNodeKind::MathMultiply { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a * b);
                    }
                    ShaderNodeKind::MathClamp { min, max } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.clamp(*min, *max));
                    }
                    ShaderNodeKind::MapRange { from_min, from_max, to_min, to_max } => {
                        let v = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*from_min);
                        let t = (v - from_min) / (from_max - from_min).max(1e-6);
                        scalars.insert(node.id.clone(), to_min + (to_max - to_min) * t);
                    }
                    ShaderNodeKind::Invert => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                        colors.insert(node.id.clone(), [1.0 - c[0], 1.0 - c[1], 1.0 - c[2]]);
                    }
                    ShaderNodeKind::HueSaturation { hue_shift, sat, val } => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.5; 3]);
                        let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                        let h = (hue_shift.rem_euclid(1.0) * std::f32::consts::TAU).cos();
                        let mix_v = [((lum + (c[0] - lum) * sat) * val * (0.9 + 0.1 * h)).max(0.0), ((lum + (c[1] - lum) * sat) * val).max(0.0), ((lum + (c[2] - lum) * sat) * val).max(0.0)];
                        colors.insert(node.id.clone(), mix_v);
                    }
                    ShaderNodeKind::BrightContrast { bright, contrast } => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.5; 3]);
                        let k = 1.0 + contrast;
                        colors.insert(node.id.clone(), [((c[0] - 0.5) * k + 0.5 + bright).max(0.0), ((c[1] - 0.5) * k + 0.5 + bright).max(0.0), ((c[2] - 0.5) * k + 0.5 + bright).max(0.0)]);
                    }
                    ShaderNodeKind::Gamma { gamma } => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.5; 3]);
                        colors.insert(node.id.clone(), [c[0].max(0.0).powf(*gamma), c[1].max(0.0).powf(*gamma), c[2].max(0.0).powf(*gamma)]);
                    }
                    ShaderNodeKind::CombineColor { r, g, b } => {
                        let cr = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Red").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*r);
                        let cg = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Green").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*g);
                        let cb = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Blue").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*b);
                        colors.insert(node.id.clone(), [cr, cg, cb]);
                    }
                    ShaderNodeKind::Emission { color, strength } => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or(*color);
                        bsdf.emission_color = c;
                        bsdf.emission_strength = *strength;
                    }
                    ShaderNodeKind::RgbConstant { rgb } => {
                        colors.insert(node.id.clone(), *rgb);
                    }
                    ShaderNodeKind::Blackbody { temperature_k } => {
                        // Tanner Helland Kelvin -> linear RGB approximation
                        let t = (temperature_k.clamp(1000.0, 40000.0)) / 100.0;
                        let r = if t <= 66.0 { 1.0 } else { (329.69873 * (t - 60.0).powf(-0.13320476) / 255.0).clamp(0.0, 1.0) };
                        let g = if t <= 66.0 { (99.4708 * t.ln() - 161.11957) / 255.0 } else { 288.12217 * (t - 60.0).powf(-0.07551485) / 255.0 }.clamp(0.0, 1.0);
                        let b = if t >= 66.0 { 1.0 } else if t <= 19.0 { 0.0 } else { ((138.51773 * (t - 10.0).ln() - 305.0448) / 255.0).clamp(0.0, 1.0) };
                        colors.insert(node.id.clone(), [r, g, b]);
                    }
                    ShaderNodeKind::MathSubtract { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a - b);
                    }
                    ShaderNodeKind::MathDivide { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), if b.abs() > 1e-8 { a / b } else { 0.0 });
                    }
                    ShaderNodeKind::MathPower { exponent } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*exponent);
                        scalars.insert(node.id.clone(), a.max(0.0).powf(b));
                    }
                    ShaderNodeKind::MathSine => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.sin());
                    }
                    ShaderNodeKind::MathCosine => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.cos());
                    }
                    ShaderNodeKind::MathAbs => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.abs());
                    }
                    ShaderNodeKind::MathModulo { divisor } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), if divisor.abs() > 1e-8 { a.rem_euclid(*divisor) } else { 0.0 });
                    }
                    ShaderNodeKind::SeparateColor { channel } => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                        let v = c[(*channel).min(2)];
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v]);
                    }
                    ShaderNodeKind::MixFloat { factor, a, b } => {
                        let f = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Factor").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*factor).clamp(0.0, 1.0);
                        let va = self.links.iter().find(|l| l.to == node.id && l.to_socket == "A").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*a);
                        let vb = self.links.iter().find(|l| l.to == node.id && l.to_socket == "B").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*b);
                        scalars.insert(node.id.clone(), va + (vb - va) * f);
                    }
                    ShaderNodeKind::Fresnel { ior } => {
                        // Schlick approximation evaluated at normal-incidence view dot proxy
                        let f0 = ((ior - 1.0) / (ior + 1.0)).powi(2).clamp(0.0, 1.0);
                        let cos_t = p_cur.z.abs().clamp(0.0, 1.0) as f32;
                        let fr = f0 + (1.0 - f0) * (1.0 - cos_t).powi(5);
                        scalars.insert(node.id.clone(), fr);
                    }
                    ShaderNodeKind::Wavelength { nm } => {
                        // Smooth spectral RGB approximation in [380, 750] nm
                        let w = nm.clamp(380.0, 750.0);
                        let (r, g, b) = if w < 440.0 { ((440.0 - w) / 60.0, 0.0, 1.0) }
                        else if w < 490.0 { (0.0, (w - 440.0) / 50.0, 1.0) }
                        else if w < 510.0 { (0.0, 1.0, (510.0 - w) / 20.0) }
                        else if w < 580.0 { ((w - 510.0) / 70.0, 1.0, 0.0) }
                        else if w < 645.0 { (1.0, (645.0 - w) / 65.0, 0.0) }
                        else { (1.0, 0.0, 0.0) };
                        colors.insert(node.id.clone(), [r, g, b]);
                    }
                    ShaderNodeKind::ValueFloat { value } => {
                        scalars.insert(node.id.clone(), *value);
                    }
                    ShaderNodeKind::MathMin { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.min(*constant));
                    }
                    ShaderNodeKind::MathMax { constant } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.max(*constant));
                    }
                    ShaderNodeKind::MathFloor => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.floor());
                    }
                    ShaderNodeKind::MathCeil => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.ceil());
                    }
                    ShaderNodeKind::MathRound => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.round());
                    }
                    ShaderNodeKind::MathSqrt => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.max(0.0).sqrt());
                    }
                    ShaderNodeKind::MathLog => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        scalars.insert(node.id.clone(), a.max(1e-6).ln());
                    }
                    ShaderNodeKind::MathExp => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.exp());
                    }
                    ShaderNodeKind::MathNegate => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), -a);
                    }
                    ShaderNodeKind::MathSmoothstep { edge0, edge1 } => {
                        let x = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
                        scalars.insert(node.id.clone(), t * t * (3.0 - 2.0 * t));
                    }
                    ShaderNodeKind::SeparateXyz { axis } => {
                        let v = match (*axis).min(2) { 0 => p_cur.x, 1 => p_cur.y, _ => p_cur.z } as f32;
                        scalars.insert(node.id.clone(), v);
                    }
                    ShaderNodeKind::CombineXyz { x, y, z } => {
                        p_cur = Vec3::new(*x as f64, *y as f64, *z as f64);
                        colors.insert(node.id.clone(), [*x, *y, *z]);
                    }
                    ShaderNodeKind::RgbToBw => {
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                        let bw = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                        scalars.insert(node.id.clone(), bw);
                        colors.insert(node.id.clone(), [bw, bw, bw]);
                    }
                    ShaderNodeKind::LayerWeight { blend } => {
                        let cos_t = p_cur.z.abs().clamp(0.0, 1.0) as f32;
                        let facing = 1.0 - cos_t.powf((1.0 - blend.clamp(0.0, 0.99)).max(0.01));
                        scalars.insert(node.id.clone(), facing);
                    }
                    ShaderNodeKind::Squeeze { width, center } => {
                        let v = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), 1.0 / (1.0 + (-(v - center) * width).exp()));
                    }
                    ShaderNodeKind::MathFract => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.rem_euclid(1.0));
                    }
                    ShaderNodeKind::MathSign => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 });
                    }
                    ShaderNodeKind::MathAtan2 => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let b = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value2").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        scalars.insert(node.id.clone(), a.atan2(b));
                    }
                    ShaderNodeKind::MathTan => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.tan());
                    }
                    ShaderNodeKind::MathDegrees => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.to_degrees());
                    }
                    ShaderNodeKind::MathRadians => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.to_radians());
                    }
                    ShaderNodeKind::MathSnap { increment } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let s = if increment.abs() > 1e-6 { (a / increment).floor() * increment } else { a };
                        scalars.insert(node.id.clone(), s);
                    }
                    ShaderNodeKind::MathPingPong { scale } => {
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let pp = if scale.abs() > 1e-6 { (a.rem_euclid(2.0 * scale) - scale).abs() } else { 0.0 };
                        scalars.insert(node.id.clone(), scale.abs() - pp);
                    }
                    ShaderNodeKind::TexGabor { scale, orientation } => {
                        let k = p_cur.x * orientation.cos() + p_cur.y * orientation.sin();
                        let env = (-((p_cur.x * p_cur.x + p_cur.y * p_cur.y) * scale * 0.25)).exp();
                        let g = (0.5 + 0.5 * (k * scale * std::f64::consts::TAU).cos() * env) as f32;
                        scalars.insert(node.id.clone(), g);
                        colors.insert(node.id.clone(), [g, g, g]);
                    }
                    ShaderNodeKind::TexMagic { scale, depth } => {
                        let s = (*scale).max(0.01);
                        let mut v = ((p_cur.x * s).sin() + (p_cur.y * s).cos() + (p_cur.z * s).sin()) / 3.0;
                        for _ in 0..(*depth).min(4) { v = (v * std::f64::consts::PI).sin(); }
                        let f = (0.5 + 0.5 * v) as f32;
                        colors.insert(node.id.clone(), [f, 1.0 - f, (f * 2.0).sin().abs()]);
                    }
                    ShaderNodeKind::TexSky { elevation_rad } => {
                        let t = (p_cur.z as f32 * 0.5 + elevation_rad.sin() * 0.5).clamp(0.0, 1.0);
                        colors.insert(node.id.clone(), [0.7 - 0.5 * t, 0.8 - 0.35 * t, 0.95]);
                    }
                    ShaderNodeKind::TexEnvironment { exposure } => {
                        let m = 2.0_f32.powf(*exposure);
                        let v = (p_cur.z as f32 * 0.5 + 0.5).clamp(0.0, 1.0) * m;
                        colors.insert(node.id.clone(), [v * 0.8, v * 0.9, v]);
                    }
                    ShaderNodeKind::TexImage { tint } | ShaderNodeKind::VertexColor { color: tint } => {
                        colors.insert(node.id.clone(), *tint);
                    }
                    ShaderNodeKind::TexIes { strength } => {
                        let f = ((p_cur.z.abs() as f32).powi(2) * strength).max(0.0);
                        scalars.insert(node.id.clone(), f);
                        colors.insert(node.id.clone(), [f, f, f]);
                    }
                    ShaderNodeKind::BsdfDiffuse { roughness } => {
                        bsdf.roughness = roughness.clamp(0.0, 1.0);
                        bsdf.metallic = 0.0;
                    }
                    ShaderNodeKind::BsdfGlass { ior, roughness } => {
                        bsdf.ior = *ior;
                        bsdf.roughness = roughness.clamp(0.0, 1.0);
                        bsdf.metallic = 0.0;
                    }
                    ShaderNodeKind::BsdfMetallic { metallic, roughness } => {
                        bsdf.metallic = metallic.clamp(0.0, 1.0);
                        bsdf.roughness = roughness.clamp(0.0, 1.0);
                    }
                    ShaderNodeKind::BsdfRefraction { ior } => { bsdf.ior = *ior; }
                    ShaderNodeKind::BsdfTranslucent { color } => { bsdf.base_color = *color; bsdf.roughness = 0.8; }
                    ShaderNodeKind::BsdfTransparent => { bsdf.base_color = [1.0, 1.0, 1.0]; bsdf.roughness = 0.0; }
                    ShaderNodeKind::BsdfSheen { roughness } | ShaderNodeKind::BsdfToon { size: roughness } | ShaderNodeKind::BsdfAnisotropic { anisotropy: roughness } | ShaderNodeKind::BsdfHair { offset: roughness } => {
                        bsdf.roughness = roughness.clamp(0.0, 1.0);
                    }
                    ShaderNodeKind::SubsurfaceScattering { radius } => { scalars.insert(node.id.clone(), *radius); }
                    ShaderNodeKind::Holdout => { bsdf.base_color = [0.0, 0.0, 0.0]; bsdf.emission_strength = 0.0; }
                    ShaderNodeKind::Background { strength } => { bsdf.emission_strength = (*strength).max(0.0); }
                    ShaderNodeKind::AddShader | ShaderNodeKind::MixShader { .. } => {
                        let t = match &node.kind { ShaderNodeKind::MixShader { factor } => factor.clamp(0.0, 1.0), _ => 0.5 };
                        scalars.insert(node.id.clone(), t);
                    }
                    ShaderNodeKind::VolumeAbsorption { density } | ShaderNodeKind::VolumeScatter { density, .. } | ShaderNodeKind::VolumePrincipled { density } => {
                        scalars.insert(node.id.clone(), (*density).max(0.0));
                    }
                    ShaderNodeKind::AmbientOcclusion { distance } | ShaderNodeKind::BevelNormal { radius: distance } | ShaderNodeKind::Wireframe { size: distance } => {
                        let v = (1.0 / (1.0 + p_cur.length() as f32 / distance.max(1e-4))).clamp(0.0, 1.0);
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v]);
                    }
                    ShaderNodeKind::Bump { strength } | ShaderNodeKind::NormalMap { strength } | ShaderNodeKind::Displacement { scale: strength } | ShaderNodeKind::VectorDisplacement { scale: strength } => {
                        let h = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Height").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), h * strength);
                    }
                    ShaderNodeKind::VectorMathDot => {
                        scalars.insert(node.id.clone(), p_cur.dot(Vec3::Z) as f32);
                    }
                    ShaderNodeKind::VectorMathCross => {
                        let cr = p_cur.cross(Vec3::Z);
                        colors.insert(node.id.clone(), [cr.x as f32, cr.y as f32, cr.z as f32]);
                    }
                    ShaderNodeKind::VectorMathNormalize => {
                        let n = p_cur.try_normalize().unwrap_or(Vec3::Z);
                        colors.insert(node.id.clone(), [n.x as f32, n.y as f32, n.z as f32]);
                    }
                    ShaderNodeKind::VectorMathLength => {
                        scalars.insert(node.id.clone(), p_cur.length() as f32);
                    }
                    ShaderNodeKind::VectorRotate { angle_rad } => {
                        let (c, s) = (angle_rad.cos() as f64, angle_rad.sin() as f64);
                        p_cur = Vec3::new(p_cur.x * c - p_cur.y * s, p_cur.x * s + p_cur.y * c, p_cur.z);
                        colors.insert(node.id.clone(), [p_cur.x as f32, p_cur.y as f32, p_cur.z as f32]);
                    }
                    ShaderNodeKind::VectorTransform | ShaderNodeKind::UvMap => {
                        colors.insert(node.id.clone(), [p_cur.x as f32, p_cur.y as f32, p_cur.z as f32]);
                    }
                    ShaderNodeKind::RadialTiling { sides } => {
                        let ang = p_cur.y.atan2(p_cur.x) as f32;
                        let sect = (ang / (std::f32::consts::TAU / sides.max(1.0))).fract().abs();
                        scalars.insert(node.id.clone(), sect);
                        colors.insert(node.id.clone(), [sect, sect, sect]);
                    }
                    ShaderNodeKind::LightFalloff { smooth } => {
                        let d2 = (p_cur.length_sq() as f32) + smooth.max(0.0);
                        scalars.insert(node.id.clone(), 1.0 / d2.max(1e-6));
                    }
                    ShaderNodeKind::Raycast { distance, .. } => {
                        // CPU material preview lacks a scene BVH; report miss defaults matching Cycles (`raycast.h:121-125`).
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [(*distance).max(0.0), 0.0, 0.0]);
                    }
                    ShaderNodeKind::CameraData => {
                        // CPU material preview lacks camera state; report unit view vector and zero depth.
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [0.0, 0.0, 1.0]);
                    }
                    ShaderNodeKind::NewGeometry => {
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [p_cur.x as f32, p_cur.y as f32, p_cur.z as f32]);
                    }
                    ShaderNodeKind::LightPath => {
                        // CPU material preview evaluates direct camera-ray defaults.
                        scalars.insert(node.id.clone(), 1.0);
                        colors.insert(node.id.clone(), [1.0, 1.0, 1.0]);
                    }
                    ShaderNodeKind::ObjectInfo => {
                        // CPU material preview lacks per-object scene metadata.
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [1.0, 1.0, 1.0]);
                    }
                    ShaderNodeKind::NormalVec { direction } => {
                        let dlen = (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]).sqrt().max(1e-8);
                        let d = [direction[0] / dlen, direction[1] / dlen, direction[2] / dlen];
                        let n_in = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Normal").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0, 0.0, 1.0]);
                        let nlen = (n_in[0] * n_in[0] + n_in[1] * n_in[1] + n_in[2] * n_in[2]).sqrt().max(1e-8);
                        let dot_v = (d[0] * n_in[0] + d[1] * n_in[1] + d[2] * n_in[2]) / nlen;
                        scalars.insert(node.id.clone(), dot_v);
                        colors.insert(node.id.clone(), d);
                    }
                    ShaderNodeKind::FloatCurve { min_x, max_x, extrapolate, table } => {
                        let fac = self.links.iter().find(|l| l.to == node.id && matches!(l.to_socket.as_str(), "Fac" | "Factor")).and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        let v_in = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                        let rel = (v_in - min_x) / (max_x - min_x).max(1e-6);
                        let mapped = crate::shader_curves::eval_float_ramp_lookup(table, rel, *extrapolate);
                        let out = (1.0 - fac) * v_in + fac * mapped;
                        scalars.insert(node.id.clone(), out);
                        colors.insert(node.id.clone(), [out, out, out]);
                    }
                    ShaderNodeKind::RgbCurve { min_x, max_x, extrapolate, table } | ShaderNodeKind::VectorCurve { min_x, max_x, extrapolate, table } => {
                        let fac = self.links.iter().find(|l| l.to == node.id && matches!(l.to_socket.as_str(), "Fac" | "Factor")).and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        let c_in = self.links.iter().find(|l| l.to == node.id && matches!(l.to_socket.as_str(), "Color" | "Vector")).and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                        let span = (max_x - min_x).max(1e-6);
                        let r = crate::shader_curves::eval_rgb_ramp_lookup(table, (c_in[0] - min_x) / span, *extrapolate)[0];
                        let g = crate::shader_curves::eval_rgb_ramp_lookup(table, (c_in[1] - min_x) / span, *extrapolate)[1];
                        let b = crate::shader_curves::eval_rgb_ramp_lookup(table, (c_in[2] - min_x) / span, *extrapolate)[2];
                        colors.insert(node.id.clone(), [(1.0 - fac) * c_in[0] + fac * r, (1.0 - fac) * c_in[1] + fac * g, (1.0 - fac) * c_in[2] + fac * b]);
                    }
                    ShaderNodeKind::Tangent { radial, axis } => {
                        let t = if *radial {
                            let gx = p_cur.x as f32 - 0.5;
                            let gy = p_cur.y as f32 - 0.5;
                            let gz = p_cur.z as f32 - 0.5;
                            match axis % 3 { 0 => [0.0, -gz, gy], 1 => [-gz, 0.0, gx], _ => [-gy, gx, 0.0] }
                        } else { [1.0, 0.0, 0.0] };
                        colors.insert(node.id.clone(), t);
                    }
                    ShaderNodeKind::HairInfo | ShaderNodeKind::PointInfo | ShaderNodeKind::VolumeInfo | ShaderNodeKind::ParticleInfo => {
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [0.0, 0.0, 0.0]);
                    }
                    ShaderNodeKind::BsdfRayPortal { color } => {
                        bsdf.base_color = *color;
                    }
                    ShaderNodeKind::VolumeCoefficients { scatter, absorption, .. } => {
                        scalars.insert(node.id.clone(), (scatter[0] + absorption[0]).max(0.0));
                    }
                    ShaderNodeKind::EeveeSpecular { base_color, roughness, .. } => {
                        bsdf.base_color = *base_color;
                        bsdf.roughness = roughness.clamp(0.0, 1.0);
                    }
                    ShaderNodeKind::Attribute { .. } => {
                        // CPU material preview lacks mesh attribute buffers; emit attribute-not-found defaults.
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [0.0, 0.0, 0.0]);
                    }
                    ShaderNodeKind::VertexColorAttr { fallback, .. } => {
                        scalars.insert(node.id.clone(), 1.0);
                        colors.insert(node.id.clone(), *fallback);
                    }
                    ShaderNodeKind::Group { .. } | ShaderNodeKind::CustomGroup { .. } => {
                        // Unflattened group placeholders produce neutral defaults on CPU preview.
                        scalars.insert(node.id.clone(), 0.0);
                        colors.insert(node.id.clone(), [0.0, 0.0, 0.0]);
                    }
                    ShaderNodeKind::OutputAov { is_color, .. } => {
                        if *is_color {
                            let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                            colors.insert(node.id.clone(), c);
                        } else {
                            let v = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Value").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(0.0);
                            scalars.insert(node.id.clone(), v);
                            colors.insert(node.id.clone(), [v, v, v]);
                        }
                    }
                    ShaderNodeKind::OutputLight => {}
                    ShaderNodeKind::OutputLineStyle { color, color_fac, alpha, alpha_fac, use_clamp, .. } => {
                        let base_c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Base Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or([0.0; 3]);
                        let c = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color").and_then(|l| colors.get(&l.from).copied()).unwrap_or(*color);
                        let cf = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Color Fac").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*color_fac);
                        let base_a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Base Alpha").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(1.0);
                        let a = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Alpha").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*alpha);
                        let af = self.links.iter().find(|l| l.to == node.id && l.to_socket == "Alpha Fac").and_then(|l| scalars.get(&l.from).copied()).unwrap_or(*alpha_fac).clamp(0.0, 1.0);
                        let mut out_c = lerp3(base_c, c, cf);
                        let mut out_a = base_a + (a - base_a) * af;
                        if *use_clamp {
                            out_c = [out_c[0].clamp(0.0, 1.0), out_c[1].clamp(0.0, 1.0), out_c[2].clamp(0.0, 1.0)];
                            out_a = out_a.clamp(0.0, 1.0);
                        }
                        colors.insert(node.id.clone(), out_c);
                        scalars.insert(node.id.clone(), out_a);
                        bsdf.base_color = out_c;
                        bsdf.alpha = out_a;
                    }
                    ShaderNodeKind::Script { .. } => {
                        // OSL runtime unavailable; do not fake execution.
                    }
                    ShaderNodeKind::ShaderToRgb => {
                        let out_c = [
                            bsdf.base_color[0] + bsdf.emission_color[0] * bsdf.emission_strength,
                            bsdf.base_color[1] + bsdf.emission_color[1] * bsdf.emission_strength,
                            bsdf.base_color[2] + bsdf.emission_color[2] * bsdf.emission_strength,
                        ];
                        colors.insert(node.id.clone(), out_c);
                        scalars.insert(node.id.clone(), bsdf.alpha);
                    }
                    ShaderNodeKind::UvAlongStroke { .. } => {
                        colors.insert(node.id.clone(), [p_cur.x as f32, p_cur.y as f32, 0.0]);
                    }
                }
                done.insert(node.id.clone());
                progressed = true;
            }
            if !progressed { break; }
        }
        bsdf
    }
}

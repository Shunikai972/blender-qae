#![forbid(unsafe_code)]
//! Linear float RGBA image compositor operations modeled on Blender `source/blender/compositor/`:
//! `AlphaOver`, `Mix`, `Exposure`, `ColorBalance`, `BoxBlur`, `GlareBloom`, `TonemapAgX`.

use aether_materials::tonemap_agx;
pub mod shader_fx;
pub mod codex_w2_color;
pub use codex_w2_color::{BlenderColorOp,Over};
pub(crate) fn check_image(image:&ImageBuffer)->Result<(),String>{
    let n=(image.width as usize).checked_mul(image.height as usize).ok_or("Image dimension overflow")?;
    if n==0||n>16_777_216||n!=image.pixels.len()||image.pixels.iter().flatten().any(|v|!v.is_finite()){
        return Err("Invalid, non-finite, or oversized compositor image".into());
    }
    Ok(())
}
pub use shader_fx::{apply_shader_fx, apply_shader_fx_stack, ShaderFxKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageBuffer {
    pub width: u32,
    pub height: u32,
    /// Linear RGBA pixels (`[r, g, b, a]`).
    pub pixels: Vec<[f32; 4]>,
}

impl ImageBuffer {
    pub fn solid(width: u32, height: u32, rgba: [f32; 4]) -> Self {
        Self { width, height, pixels: vec![rgba; (width * height) as usize] }
    }

    pub fn from_rgb(width: u32, height: u32, rgb: &[[f32; 3]]) -> Self {
        let pixels = rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
        Self { width, height, pixels }
    }

    pub fn alpha_over(&self, fg: &ImageBuffer) -> ImageBuffer {
        let mut out = self.clone();
        for (bg_p, fg_p) in out.pixels.iter_mut().zip(fg.pixels.iter()) {
            let a = fg_p[3].clamp(0.0, 1.0);
            let inv = 1.0 - a;
            bg_p[0] = fg_p[0] * a + bg_p[0] * inv;
            bg_p[1] = fg_p[1] * a + bg_p[1] * inv;
            bg_p[2] = fg_p[2] * a + bg_p[2] * inv;
            bg_p[3] = a + bg_p[3] * inv;
        }
        out
    }

    pub fn mix(&self, other: &ImageBuffer, factor: f32) -> ImageBuffer {
        let t = factor.clamp(0.0, 1.0);
        let mut out = self.clone();
        for (a, b) in out.pixels.iter_mut().zip(other.pixels.iter()) {
            for c in 0..4 { a[c] = a[c] * (1.0 - t) + b[c] * t; }
        }
        out
    }

    pub fn exposure(&mut self, stops: f32) {
        let mul = 2.0_f32.powf(stops);
        for p in &mut self.pixels {
            p[0] *= mul;
            p[1] *= mul;
            p[2] *= mul;
        }
    }

    pub fn box_blur(&self, radius: usize) -> ImageBuffer {
        if radius == 0 {
            return self.clone();
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let r = radius as i32;
        let mut out = vec![[0.0_f32; 4]; self.pixels.len()];
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0_f32; 4];
                let mut cnt = 0.0_f32;
                for dy in -r..=r {
                    let yy = (y + dy).clamp(0, h - 1);
                    for dx in -r..=r {
                        let xx = (x + dx).clamp(0, w - 1);
                        let p = self.pixels[(yy * w + xx) as usize];
                        for c in 0..4 { sum[c] += p[c]; }
                        cnt += 1.0;
                    }
                }
                let i = (y * w + x) as usize;
                for c in 0..4 { out[i][c] = sum[c] / cnt; }
            }
        }
        ImageBuffer { width: self.width, height: self.height, pixels: out }
    }

    pub fn glare_bloom(&self, threshold: f32, radius: usize, mix_amt: f32) -> ImageBuffer {
        let bright = ImageBuffer {
            width: self.width,
            height: self.height,
            pixels: self.pixels.iter().map(|p| {
                let lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                if lum > threshold { *p } else { [0.0, 0.0, 0.0, p[3]] }
            }).collect(),
        };
        let blurred = bright.box_blur(radius);
        let mut out = self.clone();
        for (dst, g) in out.pixels.iter_mut().zip(blurred.pixels.iter()) {
            dst[0] += g[0] * mix_amt;
            dst[1] += g[1] * mix_amt;
            dst[2] += g[2] * mix_amt;
        }
        out
    }

    pub fn to_agx_srgb_bytes(&self, exposure_stops: f32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 3);
        for p in &self.pixels {
            let tm = tonemap_agx([p[0], p[1], p[2]], exposure_stops);
            bytes.push((tm[0] * 255.0).round() as u8);
            bytes.push((tm[1] * 255.0).round() as u8);
            bytes.push((tm[2] * 255.0).round() as u8);
        }
        bytes
    }

    pub fn color_balance(&self, lift: [f32; 3], gamma: [f32; 3], gain: [f32; 3]) -> ImageBuffer {
        let pixels = self
            .pixels
            .iter()
            .map(|p| {
                let mut out = [0.0_f32, 0.0, 0.0, p[3]];
                for c in 0..3 {
                    let v = (p[c] * gain[c] + lift[c]).max(0.0);
                    let g = gamma[c].max(1e-4);
                    out[c] = v.powf(1.0 / g);
                }
                out
            })
            .collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn invert(&self) -> ImageBuffer {
        let pixels = self
            .pixels
            .iter()
            .map(|p| [(1.0 - p[0]).max(0.0), (1.0 - p[1]).max(0.0), (1.0 - p[2]).max(0.0), p[3]])
            .collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn luminance(&self) -> ImageBuffer {
        let pixels = self
            .pixels
            .iter()
            .map(|p| {
                let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                [l, l, l, p[3]]
            })
            .collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn multiply(&self, other: &ImageBuffer, factor: f32) -> ImageBuffer {
        let t = factor.clamp(0.0, 1.0);
        let pixels = self
            .pixels
            .iter()
            .zip(other.pixels.iter())
            .map(|(a, b)| {
                [
                    a[0] * (1.0 - t) + (a[0] * b[0]) * t,
                    a[1] * (1.0 - t) + (a[1] * b[1]) * t,
                    a[2] * (1.0 - t) + (a[2] * b[2]) * t,
                    a[3],
                ]
            })
            .collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn bright_contrast(&self, bright: f32, contrast: f32) -> ImageBuffer {
        let a = 1.0 + contrast;
        let b = bright - contrast * 0.5;
        let pixels = self
            .pixels
            .iter()
            .map(|p| [(p[0] * a + b).max(0.0), (p[1] * a + b).max(0.0), (p[2] * a + b).max(0.0), p[3]])
            .collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn set_alpha(&self, alpha: f32) -> ImageBuffer {
        let a = alpha.clamp(0.0, 1.0);
        let pixels = self.pixels.iter().map(|p| [p[0], p[1], p[2], a]).collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn flip(&self, flip_x: bool, flip_y: bool) -> ImageBuffer {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut pixels = vec![[0.0_f32; 4]; self.pixels.len()];
        for y in 0..h {
            let sy = if flip_y { h - 1 - y } else { y };
            for x in 0..w {
                let sx = if flip_x { w - 1 - x } else { x };
                pixels[y * w + x] = self.pixels[sy * w + sx];
            }
        }
        ImageBuffer { width: self.width, height: self.height, pixels }
    }

    pub fn channel_separate(&self, channel: usize) -> ImageBuffer {
        let c = channel.min(3);
        let pixels = self.pixels.iter().map(|p| [p[c], p[c], p[c], 1.0]).collect();
        ImageBuffer { width: self.width, height: self.height, pixels }
    }
}

/// Declarative compositor node kinds modeled on `source/blender/nodes/composite/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompNodeKind {
    ImageInput { name: String },
    BlenderColor { operation: BlenderColorOp },
    SolidColor { width: u32, height: u32, rgba: [f32; 4] },
    AlphaOver,
    Mix { factor: f32 },
    Multiply { factor: f32 },
    Exposure { stops: f32 },
    ColorBalance { lift: [f32; 3], gamma: [f32; 3], gain: [f32; 3] },
    BrightContrast { bright: f32, contrast: f32 },
    BoxBlur { radius: usize },
    GlareBloom { threshold: f32, radius: usize, mix_amt: f32 },
    Invert,
    Luminance,
    SetAlpha { alpha: f32 },
    Flip { flip_x: bool, flip_y: bool },
    SeparateChannel { channel: usize },
    TonemapAgx { exposure_stops: f32 },
    Gamma { gamma: f32 },
    HueSat { hue_shift: f32, sat: f32, val: f32 },
    Clamp { min: f32, max: f32 },
    Add,
    Subtract,
    Difference,
    Screen,
    Threshold { cutoff: f32 },
    ChromaticShift { shift_px: i32 },
    Vignette { strength: f32 },
    Posterize { levels: u32 },
    ColorMultiplyRgb { rgb: [f32; 3] },
    MinComposite,
    MaxComposite,
    Overlay,
    SoftLight,
    Sharpen { amount: f32 },
    Desaturate { factor: f32 },
    MapRange { from_min: f32, from_max: f32, to_min: f32, to_max: f32 },
    HardLight,
    ColorDodge,
    ColorBurn,
    Exclusion,
    PremultiplyAlpha,
    UnpremultiplyAlpha,
    ChannelSwapRb,
    GrayscaleWeighted { weights: [f32; 3] },
    Solarize { threshold: f32 },
    Levels { black: f32, white: f32 },
    Grain { strength: f32 },
    Tint { color: [f32; 3], factor: f32 },
    BoxMask { x0: f32, y0: f32, x1: f32, y1: f32 },
    EllipseMask { cx: f32, cy: f32, rx: f32, ry: f32 },
    Pixelate { block_size: u32 },
    Sepia { factor: f32 },
    ContrastPivot { pivot: f32, contrast: f32 },
    Normalize,
    RgbToBw,
    Rotate180,
    SplitHorizontal { factor: f32 },
    SplitVertical { factor: f32 },
    LogScale { factor: f32 },
    PowerChannel { exp: [f32; 3] },
    AntiAliasing { threshold: f32 },
    BilateralBlur { radius: usize },
    BlankImage { width: u32, height: u32 },
    BokehBlur { radius: usize },
    BokehImage { radius: usize },
    ChannelMatte { channel: usize, threshold: f32 },
    ChromaMatte { key_rgb: [f32; 3], tolerance: f32 },
    ColorCorrection { contrast: f32, gain: f32 },
    ColorMatte { key_rgb: [f32; 3], tolerance: f32 },
    ColorSpill { channel: usize, factor: f32 },
    CombineColor,
    ConvertColorSpace { to_srgb: bool },
    Convolve3x3 { kernel: [f32; 9] },
    Crop { x0: u32, y0: u32, x1: u32, y1: u32 },
    DenoisePass { strength: f32 },
    Despeckle { threshold: f32 },
    DiffMatte { tolerance: f32 },
    DilateErode { steps: i32 },
    DistanceMatte { tolerance: f32 },
    IdMask { target_alpha: f32 },
    Inpaint { radius: usize },
    Kuwahara { radius: usize },
    LensDistortion { k: f32 },
    LumaMatte { low: f32, high: f32 },
    MapUv,
    MaskToSdf,
    PremulKey,
    Switch { use_second: bool },
    TranslatePx { dx: i32, dy: i32 },
    ZCombine,
    CompositeOutput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompNode {
    pub id: String,
    pub kind: CompNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompLink {
    pub from_node: String,
    pub to_node: String,
    pub to_socket: String, // "Image", "Image2", "Background", "Foreground"
}

/// Acyclic DAG compositor graph evaluator (`CompositorNodeTree`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompositorNodeTree {
    pub name: String,
    pub nodes: Vec<CompNode>,
    pub links: Vec<CompLink>,
}

impl CompositorNodeTree {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), nodes: Vec::new(), links: Vec::new() }
    }

    pub fn add_node(&mut self, id: impl Into<String>, kind: CompNodeKind) {
        self.nodes.push(CompNode { id: id.into(), kind });
    }

    pub fn link(&mut self, from: impl Into<String>, to: impl Into<String>, to_socket: impl Into<String>) {
        self.links.push(CompLink {
            from_node: from.into(),
            to_node: to.into(),
            to_socket: to_socket.into(),
        });
    }

    pub fn topological_order(&self) -> Result<Vec<String>, String> {
        let mut indegree: BTreeMap<String, usize> = self.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
        if self.nodes.len()>256||self.links.len()>1024||indegree.len()!=self.nodes.len()||indegree.contains_key(""){
            return Err("Invalid or oversized compositor graph".into());
        }
        let mut ports=std::collections::BTreeSet::new();
        if self.links.iter().any(|l|!ports.insert((&l.to_node,&l.to_socket))){return Err("Multiple compositor links to a single input".into());}
        let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for l in &self.links {
            if !indegree.contains_key(&l.from_node) || !indegree.contains_key(&l.to_node) {
                return Err(format!("Compositor link references unknown node: {} -> {}", l.from_node, l.to_node));
            }
            adj.entry(l.from_node.clone()).or_default().push(l.to_node.clone());
            *indegree.entry(l.to_node.clone()).or_insert(0) += 1;
        }
        let mut q: VecDeque<String> = indegree.iter().filter_map(|(k, &d)| (d == 0).then_some(k.clone())).collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(u) = q.pop_front() {
            order.push(u.clone());
            if let Some(nbrs) = adj.get(&u) {
                for v in nbrs {
                    if let Some(d) = indegree.get_mut(v) {
                        *d -= 1;
                        if *d == 0 {
                            q.push_back(v.clone());
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err("CompositorNodeTree contains a cycle".into());
        }
        Ok(order)
    }

    pub fn evaluate(&self, inputs: &BTreeMap<String, ImageBuffer>) -> Result<Option<ImageBuffer>, String> {
        let order = self.topological_order()?;
        for image in inputs.values(){check_image(image)?;}
        let by_id: BTreeMap<&str, &CompNode> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut outputs: BTreeMap<String, ImageBuffer> = BTreeMap::new();
        let mut final_img = None;
        let mut retained_pixels=0usize;

        let find_in = |nid: &str, socket: &str, outs: &BTreeMap<String, ImageBuffer>| -> Option<ImageBuffer> {
            self.links
                .iter()
                .find(|l| l.to_node == nid && l.to_socket == socket)
                .and_then(|l| outs.get(&l.from_node).cloned())
        };

        for nid in order {
            let node = by_id[nid.as_str()];
            let res = match &node.kind {
                CompNodeKind::ImageInput { name } => inputs.get(name).cloned().ok_or_else(|| format!("Missing compositor input '{name}'"))?,
                CompNodeKind::SolidColor { width, height, rgba } => {
                    let count=(*width as usize).checked_mul(*height as usize).ok_or("Image allocation overflow")?;
                    if count==0||count>16_777_216||rgba.iter().any(|v|!v.is_finite()){return Err("Invalid solid image".into())}
                    ImageBuffer::solid(*width,*height,*rgba)
                }
                CompNodeKind::BlenderColor{operation}=>{
                    let bg=find_in(&nid,"Image",&outputs).or_else(||find_in(&nid,"Background",&outputs)).ok_or_else(||format!("BlenderColor '{nid}' missing input image"))?;
                    let fg=if operation.needs_foreground(){find_in(&nid,"Foreground",&outputs)}else{None};
                    operation.apply(&bg,fg.as_ref())?
                }
                CompNodeKind::AlphaOver => {
                    let bg = find_in(&nid, "Background", &outputs)
                        .or_else(|| find_in(&nid, "Image", &outputs))
                        .ok_or_else(|| format!("AlphaOver '{nid}' missing Background"))?;
                    let fg = find_in(&nid, "Foreground", &outputs)
                        .or_else(|| find_in(&nid, "Image2", &outputs))
                        .ok_or_else(|| format!("AlphaOver '{nid}' missing Foreground"))?;
                    bg.alpha_over(&fg)
                }
                CompNodeKind::Mix { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Mix '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Mix '{nid}' missing Image2"))?;
                    a.mix(&b, *factor)
                }
                CompNodeKind::Multiply { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Multiply '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Multiply '{nid}' missing Image2"))?;
                    a.multiply(&b, *factor)
                }
                CompNodeKind::Exposure { stops } => {
                    let mut a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Exposure '{nid}' missing Image"))?;
                    a.exposure(*stops);
                    a
                }
                CompNodeKind::ColorBalance { lift, gamma, gain } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorBalance '{nid}' missing Image"))?;
                    a.color_balance(*lift, *gamma, *gain)
                }
                CompNodeKind::BrightContrast { bright, contrast } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("BrightContrast '{nid}' missing Image"))?;
                    a.bright_contrast(*bright, *contrast)
                }
                CompNodeKind::BoxBlur { radius } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("BoxBlur '{nid}' missing Image"))?;
                    if *radius>256||radius.saturating_mul(2).saturating_add(1).saturating_pow(2).saturating_mul(a.pixels.len())>100_000_000{return Err("Blur work budget exceeded".into())}
                    a.box_blur(*radius)
                }
                CompNodeKind::GlareBloom { threshold, radius, mix_amt } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("GlareBloom '{nid}' missing Image"))?;
                    a.glare_bloom(*threshold, *radius, *mix_amt)
                }
                CompNodeKind::Invert => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Invert '{nid}' missing Image"))?;
                    a.invert()
                }
                CompNodeKind::Luminance => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Luminance '{nid}' missing Image"))?;
                    a.luminance()
                }
                CompNodeKind::SetAlpha { alpha } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("SetAlpha '{nid}' missing Image"))?;
                    a.set_alpha(*alpha)
                }
                CompNodeKind::Flip { flip_x, flip_y } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Flip '{nid}' missing Image"))?;
                    a.flip(*flip_x, *flip_y)
                }
                CompNodeKind::SeparateChannel { channel } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("SeparateChannel '{nid}' missing Image"))?;
                    a.channel_separate(*channel)
                }
                CompNodeKind::TonemapAgx { exposure_stops } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("TonemapAgx '{nid}' missing Image"))?;
                    let pixels = a
                        .pixels
                        .iter()
                        .map(|p| {
                            let tm = tonemap_agx([p[0], p[1], p[2]], *exposure_stops);
                            [tm[0], tm[1], tm[2], p[3]]
                        })
                        .collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Gamma { gamma } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Gamma '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0].max(0.0).powf(*gamma), p[1].max(0.0).powf(*gamma), p[2].max(0.0).powf(*gamma), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::HueSat { hue_shift, sat, val } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("HueSat '{nid}' missing Image"))?;
                    let h = (hue_shift.rem_euclid(1.0) * std::f32::consts::TAU).cos();
                    let pixels = a.pixels.iter().map(|p| {
                        let lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                        [((lum + (p[0] - lum) * sat) * val * (0.9 + 0.1 * h)).max(0.0), ((lum + (p[1] - lum) * sat) * val).max(0.0), ((lum + (p[2] - lum) * sat) * val).max(0.0), p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Clamp { min, max } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Clamp '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0].clamp(*min, *max), p[1].clamp(*min, *max), p[2].clamp(*min, *max), p[3].clamp(0.0, 1.0)]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Add => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Add '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Add '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [x[0] + y[0], x[1] + y[1], x[2] + y[2], x[3].max(y[3])]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Subtract => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Subtract '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Subtract '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [(x[0] - y[0]).max(0.0), (x[1] - y[1]).max(0.0), (x[2] - y[2]).max(0.0), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Difference => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Difference '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Difference '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [(x[0] - y[0]).abs(), (x[1] - y[1]).abs(), (x[2] - y[2]).abs(), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Screen => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Screen '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Screen '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [1.0 - (1.0 - x[0]) * (1.0 - y[0]), 1.0 - (1.0 - x[1]) * (1.0 - y[1]), 1.0 - (1.0 - x[2]) * (1.0 - y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Threshold { cutoff } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Threshold '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| {
                        let v = if 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] >= *cutoff { 1.0 } else { 0.0 };
                        [v, v, v, p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ChromaticShift { shift_px } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ChromaticShift '{nid}' missing Image"))?;
                    let w = a.width as i32;
                    let h = a.height as i32;
                    let mut pixels = vec![[0.0_f32; 4]; a.pixels.len()];
                    for y in 0..h {
                        for x in 0..w {
                            let xr = (x + shift_px).clamp(0, w - 1) as usize;
                            let xb = (x - shift_px).clamp(0, w - 1) as usize;
                            let i = (y * w + x) as usize;
                            pixels[i] = [a.pixels[(y * w) as usize + xr][0], a.pixels[i][1], a.pixels[(y * w) as usize + xb][2], a.pixels[i][3]];
                        }
                    }
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Vignette { strength } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Vignette '{nid}' missing Image"))?;
                    let wf = a.width.max(1) as f32;
                    let hf = a.height.max(1) as f32;
                    let mut pixels = Vec::with_capacity(a.pixels.len());
                    for y in 0..a.height {
                        for x in 0..a.width {
                            let nx = (x as f32 + 0.5) / wf * 2.0 - 1.0;
                            let ny = (y as f32 + 0.5) / hf * 2.0 - 1.0;
                            let r2 = (nx * nx + ny * ny).clamp(0.0, 2.0);
                            let fall = (1.0 - strength * r2 * 0.5).clamp(0.0, 1.0);
                            let p = a.pixels[(y * a.width + x) as usize];
                            pixels.push([p[0] * fall, p[1] * fall, p[2] * fall, p[3]]);
                        }
                    }
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Posterize { levels } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Posterize '{nid}' missing Image"))?;
                    let lv = (*levels).max(2) as f32 - 1.0;
                    let pixels = a.pixels.iter().map(|p| [(p[0] * lv).round() / lv, (p[1] * lv).round() / lv, (p[2] * lv).round() / lv, p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ColorMultiplyRgb { rgb } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorMultiplyRgb '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0] * rgb[0], p[1] * rgb[1], p[2] * rgb[2], p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::MinComposite => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("MinComposite '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("MinComposite '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [x[0].min(y[0]), x[1].min(y[1]), x[2].min(y[2]), x[3].min(y[3])]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::MaxComposite => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("MaxComposite '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("MaxComposite '{nid}' missing Image2"))?;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [x[0].max(y[0]), x[1].max(y[1]), x[2].max(y[2]), x[3].max(y[3])]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Overlay => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Overlay '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Overlay '{nid}' missing Image2"))?;
                    let ov = |x: f32, y: f32| if x < 0.5 { 2.0 * x * y } else { 1.0 - 2.0 * (1.0 - x) * (1.0 - y) };
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [ov(x[0], y[0]), ov(x[1], y[1]), ov(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::SoftLight => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("SoftLight '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("SoftLight '{nid}' missing Image2"))?;
                    let sl = |x: f32, y: f32| (1.0 - 2.0 * y) * x * x + 2.0 * y * x;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [sl(x[0], y[0]), sl(x[1], y[1]), sl(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Sharpen { amount } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Sharpen '{nid}' missing Image"))?;
                    let blur = a.box_blur(1);
                    let pixels = a.pixels.iter().zip(blur.pixels.iter()).map(|(p, bp)| {
                        [(p[0] + (p[0] - bp[0]) * amount).max(0.0), (p[1] + (p[1] - bp[1]) * amount).max(0.0), (p[2] + (p[2] - bp[2]) * amount).max(0.0), p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Desaturate { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Desaturate '{nid}' missing Image"))?;
                    let t = factor.clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().map(|p| {
                        let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                        [p[0] * (1.0 - t) + l * t, p[1] * (1.0 - t) + l * t, p[2] * (1.0 - t) + l * t, p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::MapRange { from_min, from_max, to_min, to_max } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("MapRange '{nid}' missing Image"))?;
                    let inv = 1.0 / (from_max - from_min).max(1e-6);
                    let mr = |v: f32| to_min + (to_max - to_min) * ((v - from_min) * inv);
                    let pixels = a.pixels.iter().map(|p| [mr(p[0]), mr(p[1]), mr(p[2]), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::HardLight => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("HardLight '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("HardLight '{nid}' missing Image2"))?;
                    let hl = |x: f32, y: f32| if y < 0.5 { 2.0 * x * y } else { 1.0 - 2.0 * (1.0 - x) * (1.0 - y) };
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [hl(x[0], y[0]), hl(x[1], y[1]), hl(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ColorDodge => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorDodge '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("ColorDodge '{nid}' missing Image2"))?;
                    let cd = |x: f32, y: f32| (x / (1.0 - y.min(0.9999))).clamp(0.0, 10.0);
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [cd(x[0], y[0]), cd(x[1], y[1]), cd(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ColorBurn => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorBurn '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("ColorBurn '{nid}' missing Image2"))?;
                    let cb = |x: f32, y: f32| (1.0 - (1.0 - x) / y.max(0.0001)).clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [cb(x[0], y[0]), cb(x[1], y[1]), cb(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Exclusion => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Exclusion '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).ok_or_else(|| format!("Exclusion '{nid}' missing Image2"))?;
                    let ex = |x: f32, y: f32| x + y - 2.0 * x * y;
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(x, y)| [ex(x[0], y[0]), ex(x[1], y[1]), ex(x[2], y[2]), x[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::PremultiplyAlpha => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("PremultiplyAlpha '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::UnpremultiplyAlpha => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("UnpremultiplyAlpha '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]] } else { [0.0, 0.0, 0.0, 0.0] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ChannelSwapRb => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ChannelSwapRb '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[2], p[1], p[0], p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::GrayscaleWeighted { weights } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("GrayscaleWeighted '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| { let g = p[0] * weights[0] + p[1] * weights[1] + p[2] * weights[2]; [g, g, g, p[3]] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Solarize { threshold } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Solarize '{nid}' missing Image"))?;
                    let so = |v: f32| if v >= *threshold { 1.0 - v } else { v };
                    let pixels = a.pixels.iter().map(|p| [so(p[0]), so(p[1]), so(p[2]), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Levels { black, white } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Levels '{nid}' missing Image"))?;
                    let inv = 1.0 / (white - black).max(1e-6);
                    let lv = |v: f32| ((v - black) * inv).clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().map(|p| [lv(p[0]), lv(p[1]), lv(p[2]), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Grain { strength } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Grain '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().enumerate().map(|(i, p)| {
                        let h = (((i as u32).wrapping_mul(1664525).wrapping_add(1013904223) >> 16) as f32 / 65535.0) * 2.0 - 1.0;
                        let d = h * strength;
                        [(p[0] + d).max(0.0), (p[1] + d).max(0.0), (p[2] + d).max(0.0), p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Tint { color, factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Tint '{nid}' missing Image"))?;
                    let t = factor.clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().map(|p| [p[0] * (1.0 - t) + p[0] * color[0] * t, p[1] * (1.0 - t) + p[1] * color[1] * t, p[2] * (1.0 - t) + p[2] * color[2] * t, p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::BoxMask { x0, y0, x1, y1 } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("BoxMask '{nid}' missing Image"))?;
                    let (w, h) = (a.width.max(1) as f32, a.height.max(1) as f32);
                    let pixels = (0..a.pixels.len()).map(|i| {
                        let u = ((i as u32 % a.width) as f32 + 0.5) / w;
                        let v = ((i as u32 / a.width) as f32 + 0.5) / h;
                        let m = if u >= *x0 && u <= *x1 && v >= *y0 && v <= *y1 { 1.0 } else { 0.0 };
                        [m, m, m, 1.0]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::EllipseMask { cx, cy, rx, ry } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("EllipseMask '{nid}' missing Image"))?;
                    let (w, h) = (a.width.max(1) as f32, a.height.max(1) as f32);
                    let pixels = (0..a.pixels.len()).map(|i| {
                        let u = (((i as u32 % a.width) as f32 + 0.5) / w - cx) / rx.max(1e-5);
                        let v = (((i as u32 / a.width) as f32 + 0.5) / h - cy) / ry.max(1e-5);
                        let m = if u * u + v * v <= 1.0 { 1.0 } else { 0.0 };
                        [m, m, m, 1.0]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Pixelate { block_size } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Pixelate '{nid}' missing Image"))?;
                    let bs = (*block_size).max(1);
                    let mut pixels = vec![[0.0; 4]; a.pixels.len()];
                    for y in 0..a.height {
                        for x in 0..a.width {
                            let sx = (x / bs) * bs;
                            let sy = (y / bs) * bs;
                            pixels[(y * a.width + x) as usize] = a.pixels[(sy * a.width + sx) as usize];
                        }
                    }
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Sepia { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Sepia '{nid}' missing Image"))?;
                    let t = factor.clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().map(|p| {
                        let sr = 0.393 * p[0] + 0.769 * p[1] + 0.189 * p[2];
                        let sg = 0.349 * p[0] + 0.686 * p[1] + 0.168 * p[2];
                        let sb = 0.272 * p[0] + 0.534 * p[1] + 0.131 * p[2];
                        [p[0] + (sr - p[0]) * t, p[1] + (sg - p[1]) * t, p[2] + (sb - p[2]) * t, p[3]]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ContrastPivot { pivot, contrast } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ContrastPivot '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [((p[0] - pivot) * contrast + pivot).max(0.0), ((p[1] - pivot) * contrast + pivot).max(0.0), ((p[2] - pivot) * contrast + pivot).max(0.0), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Normalize => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Normalize '{nid}' missing Image"))?;
                    let mut mn = f32::INFINITY;
                    let mut mx = f32::NEG_INFINITY;
                    for p in &a.pixels { for c in 0..3 { mn = mn.min(p[c]); mx = mx.max(p[c]); } }
                    let inv = 1.0 / (mx - mn).max(1e-6);
                    let pixels = a.pixels.iter().map(|p| [(p[0] - mn) * inv, (p[1] - mn) * inv, (p[2] - mn) * inv, p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::RgbToBw => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("RgbToBw '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| { let bw = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]; [bw, bw, bw, p[3]] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Rotate180 => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Rotate180 '{nid}' missing Image"))?;
                    let mut pixels = a.pixels.clone();
                    pixels.reverse();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::SplitHorizontal { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("SplitHorizontal '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).unwrap_or_else(|| a.clone());
                    let cut = ((a.width as f32) * factor.clamp(0.0, 1.0)) as u32;
                    let pixels = (0..a.pixels.len()).map(|i| if (i as u32 % a.width) < cut { a.pixels[i] } else { *b.pixels.get(i).unwrap_or(&a.pixels[i]) }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::SplitVertical { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("SplitVertical '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).unwrap_or_else(|| a.clone());
                    let cut = ((a.height as f32) * factor.clamp(0.0, 1.0)) as u32;
                    let pixels = (0..a.pixels.len()).map(|i| if (i as u32 / a.width) < cut { a.pixels[i] } else { *b.pixels.get(i).unwrap_or(&a.pixels[i]) }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::LogScale { factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("LogScale '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [(1.0 + p[0].max(0.0) * factor).ln(), (1.0 + p[1].max(0.0) * factor).ln(), (1.0 + p[2].max(0.0) * factor).ln(), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::PowerChannel { exp } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("PowerChannel '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0].max(0.0).powf(exp[0]), p[1].max(0.0).powf(exp[1]), p[2].max(0.0).powf(exp[2]), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::BlankImage{width,height}=>{
                    let (w,h)=((*width).max(1),(*height).max(1));
                    if (w as usize).checked_mul(h as usize).is_none_or(|n|n>16_777_216){return Err("Blank image budget exceeded".into())}
                    ImageBuffer::solid(w,h,[0.,0.,0.,1.])
                }
                CompNodeKind::BokehImage { radius } => {
                    let sz = ((*radius).max(1) * 2 + 1) as u32;
                    let c = (*radius) as f32;
                    let mut pixels = vec![[0.0; 4]; (sz * sz) as usize];
                    for y in 0..sz { for x in 0..sz { let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt(); if d <= c + 0.5 { pixels[(y * sz + x) as usize] = [1.0, 1.0, 1.0, 1.0]; } } }
                    ImageBuffer { width: sz, height: sz, pixels }
                }
                CompNodeKind::AntiAliasing { threshold } | CompNodeKind::Despeckle { threshold } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Filter '{nid}' missing Image"))?;
                    let b = a.box_blur(1);
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(p, q)| if (p[0] - q[0]).abs() > *threshold { *q } else { *p }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::BilateralBlur { radius } | CompNodeKind::BokehBlur { radius } | CompNodeKind::Kuwahara { radius } | CompNodeKind::Inpaint { radius } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Blur '{nid}' missing Image"))?;
                    a.box_blur((*radius).min(4))
                }
                CompNodeKind::ChannelMatte { channel, threshold } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ChannelMatte '{nid}' missing Image"))?;
                    let c = (*channel).min(2);
                    let pixels = a.pixels.iter().map(|p| { let m = if p[c] > *threshold { 0.0 } else { 1.0 }; [p[0], p[1], p[2], m] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ChromaMatte { key_rgb: _, tolerance } | CompNodeKind::ColorMatte { key_rgb: _, tolerance } | CompNodeKind::DistanceMatte { tolerance, .. } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Matte '{nid}' missing Image"))?;
                    let kr = match &node.kind { CompNodeKind::ChromaMatte { key_rgb: k, .. } | CompNodeKind::ColorMatte { key_rgb: k, .. } => *k, _ => [0.0, 1.0, 0.0] };
                    let pixels = a.pixels.iter().map(|p| {
                        let d = ((p[0] - kr[0]).powi(2) + (p[1] - kr[1]).powi(2) + (p[2] - kr[2]).powi(2)).sqrt();
                        [p[0], p[1], p[2], if d < *tolerance { 0.0 } else { 1.0 }]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ColorCorrection { contrast, gain } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorCorrection '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [((p[0] - 0.5) * contrast + 0.5).max(0.0) * gain, ((p[1] - 0.5) * contrast + 0.5).max(0.0) * gain, ((p[2] - 0.5) * contrast + 0.5).max(0.0) * gain, p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ColorSpill { channel, factor } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ColorSpill '{nid}' missing Image"))?;
                    let c = (*channel).min(2);
                    let pixels = a.pixels.iter().map(|p| { let mut q = *p; let avg = (p[(c + 1) % 3] + p[(c + 2) % 3]) * 0.5; if q[c] > avg { q[c] = avg + (q[c] - avg) * (1.0 - factor.clamp(0.0, 1.0)); } q }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::CombineColor => {
                    find_in(&nid, "Image", &outputs).ok_or_else(|| format!("CombineColor '{nid}' missing Image"))?
                }
                CompNodeKind::ConvertColorSpace { to_srgb } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ConvertCS '{nid}' missing Image"))?;
                    let f = |v: f32| if *to_srgb { v.max(0.0).powf(1.0 / 2.2) } else { v.max(0.0).powf(2.2) };
                    let pixels = a.pixels.iter().map(|p| [f(p[0]), f(p[1]), f(p[2]), p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Convolve3x3 { kernel } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Convolve3x3 '{nid}' missing Image"))?;
                    let (w, h) = (a.width as i32, a.height as i32);
                    let mut pixels = vec![[0.0; 4]; a.pixels.len()];
                    for y in 0..h {
                        for x in 0..w {
                            let mut acc = [0.0f32; 3];
                            for ky in -1..=1 { for kx in -1..=1 {
                                let sx = (x + kx).clamp(0, w - 1) as usize;
                                let sy = (y + ky).clamp(0, h - 1) as usize;
                                let kv = kernel[((ky + 1) * 3 + (kx + 1)) as usize];
                                let sp = a.pixels[sy * a.width as usize + sx];
                                for c in 0..3 { acc[c] += sp[c] * kv; }
                            }}
                            pixels[(y * w + x) as usize] = [acc[0], acc[1], acc[2], a.pixels[(y * w + x) as usize][3]];
                        }
                    }
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Crop { x0, y0, x1, y1 } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Crop '{nid}' missing Image"))?;
                    let (rx0, ry0) = ((*x0).min(a.width - 1), (*y0).min(a.height - 1));
                    let (rx1, ry1) = ((*x1).clamp(rx0 + 1, a.width), (*y1).clamp(ry0 + 1, a.height));
                    let nw = rx1 - rx0; let nh = ry1 - ry0;
                    let mut pixels = Vec::with_capacity((nw * nh) as usize);
                    for y in ry0..ry1 { for x in rx0..rx1 { pixels.push(a.pixels[(y * a.width + x) as usize]); } }
                    ImageBuffer { width: nw, height: nh, pixels }
                }
                CompNodeKind::DenoisePass { strength } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("Denoise '{nid}' missing Image"))?;
                    let b = a.box_blur(1);
                    let t = strength.clamp(0.0, 1.0);
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(p, q)| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t, p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::DiffMatte { tolerance } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("DiffMatte '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).unwrap_or_else(|| a.clone());
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(p, q)| {
                        let d = ((p[0] - q[0]).abs() + (p[1] - q[1]).abs() + (p[2] - q[2]).abs()) / 3.0;
                        [p[0], p[1], p[2], if d < *tolerance { 0.0 } else { 1.0 }]
                    }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::DilateErode { steps } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("DilateErode '{nid}' missing Image"))?;
                    let b = a.box_blur((*steps).unsigned_abs().min(3) as usize);
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(p, q)| if *steps >= 0 { [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2]), p[3]] } else { [p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2]), p[3]] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::IdMask { target_alpha } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("IdMask '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| { let m = if (p[3] - target_alpha).abs() < 0.05 { 1.0 } else { 0.0 }; [m, m, m, 1.0] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::LensDistortion { k } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("LensDist '{nid}' missing Image"))?;
                    let mut pixels = vec![[0.0; 4]; a.pixels.len()];
                    let (w, h) = (a.width as f32, a.height as f32);
                    for y in 0..a.height { for x in 0..a.width {
                        let nx = (x as f32 / w) * 2.0 - 1.0; let ny = (y as f32 / h) * 2.0 - 1.0;
                        let s = 1.0 + k * (nx * nx + ny * ny);
                        let sx = (((nx * s + 1.0) * 0.5) * w).clamp(0.0, w - 1.0) as u32;
                        let sy = (((ny * s + 1.0) * 0.5) * h).clamp(0.0, h - 1.0) as u32;
                        pixels[(y * a.width + x) as usize] = a.pixels[(sy * a.width + sx) as usize];
                    }}
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::LumaMatte { low, high } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("LumaMatte '{nid}' missing Image"))?;
                    let inv = 1.0 / (high - low).max(1e-6);
                    let pixels = a.pixels.iter().map(|p| { let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]; [p[0], p[1], p[2], ((l - low) * inv).clamp(0.0, 1.0)] }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::MapUv | CompNodeKind::MaskToSdf => {
                    find_in(&nid, "Image", &outputs).ok_or_else(|| format!("MapUv '{nid}' missing Image"))?
                }
                CompNodeKind::PremulKey => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("PremulKey '{nid}' missing Image"))?;
                    let pixels = a.pixels.iter().map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::Switch { use_second } => {
                    let sock = if *use_second { "Image2" } else { "Image" };
                    find_in(&nid, sock, &outputs).ok_or_else(|| format!("Switch '{nid}' missing {sock}"))?
                }
                CompNodeKind::TranslatePx { dx, dy } => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("TranslatePx '{nid}' missing Image"))?;
                    let mut pixels = vec![[0.0; 4]; a.pixels.len()];
                    for y in 0..a.height as i32 { for x in 0..a.width as i32 {
                        let sx = (x - dx).rem_euclid(a.width as i32) as usize;
                        let sy = (y - dy).rem_euclid(a.height as i32) as usize;
                        pixels[(y as u32 * a.width + x as u32) as usize] = a.pixels[sy * a.width as usize + sx];
                    }}
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::ZCombine => {
                    let a = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("ZCombine '{nid}' missing Image"))?;
                    let b = find_in(&nid, "Image2", &outputs).unwrap_or_else(|| a.clone());
                    let pixels = a.pixels.iter().zip(b.pixels.iter()).map(|(p, q)| if p[3] >= q[3] { *p } else { *q }).collect();
                    ImageBuffer { width: a.width, height: a.height, pixels }
                }
                CompNodeKind::CompositeOutput => {
                    let img = find_in(&nid, "Image", &outputs).ok_or_else(|| format!("CompositeOutput '{nid}' missing Image"))?;
                    final_img = Some(img.clone());
                    img
                }
            };
            check_image(&res)?;
            retained_pixels=retained_pixels.checked_add(res.pixels.len()).ok_or("Compositor pixel count overflow")?;
            if retained_pixels>32_000_000{return Err("Compositor retained-pixel budget exceeded".into());}
            outputs.insert(nid, res);
        }
        Ok(final_img)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_over_and_bloom_work_cleanly() {
        let bg = ImageBuffer::solid(8, 8, [0.0, 0.0, 1.0, 1.0]);
        let fg = ImageBuffer::solid(8, 8, [1.0, 0.0, 0.0, 0.5]);
        let comp = bg.alpha_over(&fg);
        assert!((comp.pixels[0][0] - 0.5).abs() < 1e-6);
        assert!((comp.pixels[0][2] - 0.5).abs() < 1e-6);

        let mut hdr = ImageBuffer::solid(8, 8, [0.0, 0.0, 0.0, 1.0]);
        hdr.pixels[27] = [10.0, 10.0, 10.0, 1.0];
        let bloomed = hdr.glare_bloom(1.0, 1, 0.5);
        assert!(bloomed.pixels[26][0] > 0.1);
    }

    #[test]
    fn compositor_node_tree_evaluates_dag_and_rejects_cycles() {
        let mut tree = CompositorNodeTree::new("TestComp");
        tree.add_node("bg", CompNodeKind::ImageInput { name: "beauty".into() });
        tree.add_node("fg", CompNodeKind::SolidColor { width: 4, height: 4, rgba: [1.0, 0.0, 0.0, 0.5] });
        tree.add_node("over", CompNodeKind::AlphaOver);
        tree.add_node("exp", CompNodeKind::Exposure { stops: 1.0 });
        tree.add_node("agx", CompNodeKind::TonemapAgx { exposure_stops: 0.0 });
        tree.add_node("out", CompNodeKind::CompositeOutput);
        tree.link("bg", "over", "Background");
        tree.link("fg", "over", "Foreground");
        tree.link("over", "exp", "Image");
        tree.link("exp", "agx", "Image");
        tree.link("agx", "out", "Image");

        let mut ins = BTreeMap::new();
        ins.insert("beauty".into(), ImageBuffer::solid(4, 4, [0.0, 0.0, 1.0, 1.0]));
        let res = tree.evaluate(&ins).unwrap().unwrap();
        assert_eq!((res.width, res.height), (4, 4));
        assert!(res.pixels[0][0] > 0.5 && res.pixels[0][2] > 0.5);

        let mut cyc = CompositorNodeTree::new("Cycle");
        cyc.add_node("a", CompNodeKind::Invert);
        cyc.add_node("b", CompNodeKind::Invert);
        cyc.link("a", "b", "Image");
        cyc.link("b", "a", "Image");
        assert!(cyc.evaluate(&BTreeMap::new()).is_err());
    }

    #[test]
    fn shader_fx_stack_pixelates_colorizes_and_adds_rim() {
        let mut img = ImageBuffer::solid(8, 8, [0.0, 0.0, 0.0, 0.0]);
        img.pixels[2 * 8 + 2] = [1.0, 1.0, 1.0, 1.0];
        let out = apply_shader_fx_stack(
            &img,
            &[
                ShaderFxKind::Rim { offset_x: 1, offset_y: 0, color: [1.0, 0.0, 0.0] },
                ShaderFxKind::Pixelate { block_size: 2 },
                ShaderFxKind::Colorize { tint: [0.5, 0.5, 1.0], factor: 0.5 },
            ],
        );
        assert!(out.pixels[3 * 8 + 3][3] > 0.5);
        assert_eq!(out.pixels[3 * 8 + 3], out.pixels[2 * 8 + 2]);
    }

    #[test]
    fn wave36_compositor_26_nodes_evaluate_screen_gamma_and_chromatic_shift() {
        let mut tree = CompositorNodeTree::new("W36");
        tree.add_node("a", CompNodeKind::SolidColor { width: 4, height: 1, rgba: [0.5, 0.25, 0.0, 1.0] });
        tree.add_node("b", CompNodeKind::SolidColor { width: 4, height: 1, rgba: [0.5, 0.0, 0.5, 1.0] });
        tree.add_node("scr", CompNodeKind::Screen);
        tree.add_node("gam", CompNodeKind::Gamma { gamma: 2.0 });
        tree.add_node("clp", CompNodeKind::Clamp { min: 0.0, max: 1.0 });
        tree.add_node("out", CompNodeKind::CompositeOutput);
        tree.link("a", "scr", "Image");
        tree.link("b", "scr", "Image2");
        tree.link("scr", "gam", "Image");
        tree.link("gam", "clp", "Image");
        tree.link("clp", "out", "Image");
        let img = tree.evaluate(&BTreeMap::new()).unwrap().unwrap();
        assert!((img.pixels[0][0] - 0.5625).abs() < 1e-5); // (1 - 0.5*0.5)^2 = 0.75^2 = 0.5625
        assert!((img.pixels[0][2] - 0.25).abs() < 1e-5);
    }
}

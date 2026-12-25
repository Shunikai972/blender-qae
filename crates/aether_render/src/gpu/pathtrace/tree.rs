//! Compile linked AETHER shader trees to WGSL. Values use vec3f, with scalar sockets in x.
//! User strings are keys only, never shader source.
use super::*;
use aether_materials::{ShaderNodeKind as K, ShaderNodeTree};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const HELPERS: &str = include_str!("procedural.wgsl");
fn f(x: f32) -> Result<String, String> {
    if x.is_finite() {
        Ok(format!("({x:?}f)"))
    } else {
        Err("Non-finite shader value".into())
    }
}
fn rgb([x, y, z]: [f32; 3]) -> Result<String, String> {
    Ok(format!("vec3f({},{},{})", f(x)?, f(y)?, f(z)?))
}

fn compile_tree(tree: &ShaderNodeTree, image: Option<(usize, u32, u32)>) -> Result<String, String> {
    compile_tree_multi(tree, &BTreeMap::new(), image)
}

fn compile_tree_multi(
    tree: &ShaderNodeTree,
    image_map: &BTreeMap<&str, (usize, u32, u32)>,
    fallback: Option<(usize, u32, u32)>,
) -> Result<String, String> {
    let out = tree.output_node.as_ref().ok_or("Missing shader output")?;
    if tree.nodes.len() > 128 || tree.links.len() > 512 {
        return Err("Shader graph too large".into());
    }
    let mut ids = BTreeMap::new();
    for (i, n) in tree.nodes.iter().enumerate() {
        if ids.insert(n.id.as_str(), i).is_some() {
            return Err("Duplicate shader node".into());
        }
    }
    let output = *ids.get(out.as_str()).ok_or("Unknown shader output")?;
    let mut links = vec![BTreeMap::new(); ids.len()];
    for l in &tree.links {
        let from = *ids.get(l.from.as_str()).ok_or("Unknown source")?;
        let to = *ids.get(l.to.as_str()).ok_or("Unknown destination")?;
        if links[to].insert(l.to_socket.as_str(), from).is_some() {
            return Err("Duplicate shader link".into());
        }
    }
    let mut needed = BTreeSet::new();
    let mut stack = vec![output];
    while let Some(i) = stack.pop() {
        if needed.insert(i) {
            stack.extend(links[i].values().copied())
        }
    }
    let mut surfaces = BTreeSet::new();
    let mut code = String::new();
    while !needed.is_empty() {
        let i = *needed
            .iter()
            .find(|&&i| links[i].values().all(|n| !needed.contains(n)))
            .ok_or("Cyclic shader")?;
        needed.remove(&i);
        let mut used = BTreeSet::new();
        let link = |name: &'static str, default: String, used: &mut BTreeSet<&'static str>| {
            used.insert(name);
            links[i]
                .get(name)
                .map(|k| format!("v{k}"))
                .unwrap_or(default)
        };
        macro_rules! val {
            ($name:expr,$def:expr) => {{
                let x = link($name, format!("vec3f({})", f($def)?), &mut used);
                format!("{x}.x")
            }};
        }
        macro_rules! col {
            ($name:expr,$def:expr) => {
                link($name, rgb($def)?, &mut used)
            };
        }
        let n = &tree.nodes[i];
        let q = if let Some(source) = links[i].get("Vector") {
            used.insert("Vector");
            format!("v{source}")
        } else {
            "world".to_string()
        };
        let shader_mix = matches!(n.kind, K::MixShader { .. } | K::AddShader);
        for (&key, k) in &links[i] {
            if surfaces.contains(k) != (shader_mix && matches!(key, "A" | "B")) {
                return Err("Invalid shader/value link".into());
            }
        }
        let normal_driven = tree.links.iter().any(|l| l.from == n.id && l.to_socket == "Normal");
        let nrm_in = if let Some(src) = links[i].get("Normal") {
            used.insert("Normal");
            format!("v{src}")
        } else {
            "vec3f(0.0)".to_string()
        };
        let mut result = None;
        let mut scalar = false;
        macro_rules! scalar {
            ($e:expr) => {{
                scalar = true;
                $e
            }};
        }
        let expr=match &n.kind{
            K::TexCoordObject=> "world".into(),
            K::UvMap=>"vec3f(uv,0.0)".into(),
            K::Mapping{offset,scale}=>format!("{q}*{}+{}",rgb(scale.map(|x|x as f32))?,rgb(offset.map(|x|x as f32))?),
            K::TexImage{tint}=>{
                let (at,w,h)=image_map.get(n.id.as_str()).copied().or(fallback).ok_or("Missing texture binding")?;
                let coord=if links[i].contains_key("Vector"){format!("{q}.xy")}else{"uv".to_string()};
                format!("sample_tex_rgb({coord},{at}u,{w}u,{h}u)*{}",rgb(*tint)?)
            },
            K::TexNoise{scale}=>scalar!(format!("noise3({q}*{})",f(*scale as f32)?)),
            K::TexVoronoi{scale}=>scalar!(format!("voronoi({q}*{})",f(*scale as f32)?)),
            K::TexGradient=>scalar!(format!("clamp({q}.x,0.0,1.0)")),
            K::TexChecker{scale}=>scalar!(format!("select(0.0,1.0,i32(dot(floor({q}*{}),vec3f(1.0)))%2==0)",f(*scale as f32)?)),
            K::TexWhiteNoise=>scalar!(format!("hash3(vec3i(bitcast<vec3u>({q})))")),
            K::TexWave{scale,distortion}=>scalar!(format!("0.5+0.5*sin({q}.x*{s}*3.14159265+noise3({q}*{s})*{})",f(*distortion as f32)?,s=f(*scale as f32)?)),
            K::TexEnvironment{exposure}=>format!("vec3f(0.8,0.9,1.0)*clamp({q}.z*0.5+0.5,0.0,1.0)*{}",f(exposure.exp2())?),
            K::TexSky{elevation_rad}=>format!("vec3f(0.7,0.8,0.95)-vec3f(0.5,0.35,0.0)*clamp({q}.z*0.5+{},0.0,1.0)",f(elevation_rad.sin()*0.5)?),
            K::TexIes{strength}=>scalar!(format!("max(0.0,{q}.z*{q}.z*{})",f(*strength)?)),
            K::TexGabor{scale,orientation}=>scalar!(format!("0.5+0.5*cos(dot({q}.xy,vec2f({},{}))*{s}*6.2831853)*exp(-dot({q}.xy,{q}.xy)*{s}*0.25)",f(orientation.cos() as f32)?,f(orientation.sin() as f32)?,s=f(*scale as f32)?)),
            K::TexMagic{scale,depth}=>format!("magic({q}*{},{}u)",f(scale.max(0.01) as f32)?,depth.min(&4)),
            K::TexBrick{scale,mortar_size,color1,color2,mortar_color}=>format!("brick({q}.xy*{},{},{},{},{})",f(*scale as f32)?,f(mortar_size.clamp(0.,0.45) as f32)?,rgb(*color1)?,rgb(*color2)?,rgb(*mortar_color)?),
            K::ValueFloat{value}=>scalar!(f(*value)?),
            K::RgbConstant{rgb:c}|K::VertexColor{color:c}=>rgb(*c)?,
            K::MixColor{a,b,factor}=>format!("mix({},{},clamp({},0.0,1.0))",col!("A",*a),col!("B",*b),val!("Factor",*factor)),
            K::MixFloat{a,b,factor}=>scalar!(format!("mix({},{},clamp({},0.0,1.0))",val!("A",*a),val!("B",*b),val!("Factor",*factor))),
            K::CombineColor{r,g,b}=>format!("vec3f({},{},{})",val!("Red",*r),val!("Green",*g),val!("Blue",*b)),
            K::CombineXyz{x,y,z}=>format!("vec3f({},{},{})",val!("X",*x),val!("Y",*y),val!("Z",*z)),
            K::SeparateColor{channel}=>scalar!(format!("{}[{}]",col!("Color",[0.;3]),channel.min(&2))),
            K::SeparateXyz{axis}=>scalar!(format!("{q}[{}]",axis.min(&2))),
            K::RgbToBw=>scalar!(format!("dot({},vec3f(0.2126,0.7152,0.0722))",col!("Color",[0.;3]))),
            K::Invert=>format!("vec3f(1.0)-{}",col!("Color",[0.;3])),
            K::Gamma{gamma}=>format!("pow(max(vec3f(0.0),{}),vec3f({}))",col!("Color",[0.5;3]),f(*gamma)?),
            K::BrightContrast{bright,contrast}=>format!("max(vec3f(0.0),({}-vec3f(0.5))*{}+vec3f({}))",col!("Color",[0.5;3]),f(1.+contrast)?,f(0.5+bright)?),
            K::HueSaturation{hue_shift,sat,val}=>{
                let c=col!("Color",[0.5;3]);
                format!("apply_hsv({c},{},{},{},1.0)",f(*hue_shift)?,f(*sat)?,f(*val)?)
            }
            K::ColorRamp{stops}=>{
                if stops.len()>64{return Err("Too many ramp stops".into())}
                let t=val!("Fac",0.5);
                let mut color=if let Some((_,c))=stops.first(){rgb(*c)?}else{format!("vec3f({t})")};
                for pair in stops.windows(2){
                    let ((a,_),(b,c))=(pair[0],pair[1]);
                    if b<=a{return Err("Unordered color ramp".into())}
                    color=format!("mix({color},{},clamp(({t}-{})/{},0.0,1.0))",rgb(c)?,f(a)?,f(b-a)?);
                }
                color
            }
            K::VectorMathNormalize=>format!("select(normalize({q}),vec3f(0.0,0.0,1.0),length({q})<1e-8)"),
            K::VectorMathLength=>scalar!(format!("length({q})")),
            K::VectorMathDot=>scalar!(format!("{q}.z")),
            K::VectorMathCross=>format!("cross({q},vec3f(0.0,0.0,1.0))"),
            K::VectorTransform=>q,
            K::VectorRotate{angle_rad}=>format!("vec3f({q}.x*{c}-{q}.y*{s},{q}.x*{s}+{q}.y*{c},{q}.z)",c=f(angle_rad.cos())?,s=f(angle_rad.sin())?),
            K::Fresnel{ior}=>{
                scalar!(format!("fresnel_dielectric_cos(facing,max({},1e-5))",f(*ior)?))
            }
            K::LayerWeight{blend}=>scalar!(format!("layer_weight_facing(facing,{})",f(*blend)?)),
            K::RadialTiling{sides}=>scalar!(format!("abs((atan2({q}.y,{q}.x)*{})%1.0)",f(sides.max(1.)/std::f32::consts::TAU)?)),
            K::LightFalloff{smooth}=>scalar!(format!("1.0/max(1e-6,dot({q},{q})+{})",f(smooth.max(0.))?)),
            K::Wireframe{size}=>scalar!(format!("select(0.0,1.0,edge<{})",f(*size)?)),
            K::Wavelength{nm}=>format!("spectrum({})",f(*nm)?),
            K::Blackbody{temperature_k}=>format!("blackbody({})",f(*temperature_k)?),
            K::MixShader{..}|K::AddShader=>{
                let a=links[i].get("A").ok_or("Missing shader A")?;
                let b=links[i].get("B").ok_or("Missing shader B")?;
                used.extend(["A","B"]);
                let (t,weight)=if let K::MixShader{factor}=n.kind{(val!("Factor",factor),"1.0")}else{("0.5".to_string(),"2.0")};
                result=Some(format!("choose_surface(s{a},s{b},{t},{weight},rng)"));
                String::new()
            }
            K::BsdfGlass{ior,..}|K::BsdfRefraction{ior}=>{
                let (kind,rough)=if let K::BsdfGlass{roughness,..}=n.kind{(3,roughness)}else{(4,0.)};
                result=Some(format!("surf({},clamp({},0.0,1.0),0.0,0.0,{kind}u,max(1.0,{}),{nrm_in})",col!("Color",[1.;3]),val!("Roughness",rough),val!("IOR",*ior)));
                String::new()
            }
            K::BsdfTransparent|K::BsdfTranslucent{..}=>{
                let (kind,tint)=if let K::BsdfTranslucent{color}=n.kind{(5,color)}else{(2,[1.;3])};
                result=Some(format!("surf({},1.0,0.0,0.0,{kind}u,1.0,{nrm_in})",col!("Color",tint)));
                String::new()
            }
            K::Background{strength}=>{
                result=Some(format!("surf({},1.0,0.0,{},1u,1.0,vec3f(0.0))",col!("Color",[1.;3]),val!("Strength",*strength)));
                String::new()
            }
            K::Holdout=>{
                result=Some("surf(vec3f(0.0),0.0,0.0,0.0,7u,1.0,vec3f(0.0))".into());
                String::new()
            }
            K::BsdfSheen{roughness}|K::BsdfToon{size:roughness}=>{
                let (kind,key)=match n.kind{
                    K::BsdfSheen{..}=>(8,"Roughness"),
                    _=>(9,"Size"),
                };
                result=Some(format!("surf({},{},0.0,0.0,{kind}u,1.0,{nrm_in})",col!("Color",[1.;3]),val!(key,*roughness)));
                String::new()
            }
            K::BsdfAnisotropic{anisotropy}=>{
                result=Some(format!("surf({},{},{},0.0,10u,1.0,{nrm_in})",col!("Color",[1.;3]),val!("Anisotropy",*anisotropy),val!("Roughness",0.5)));
                String::new()
            }
            K::BsdfHair{offset}=>{
                let is_chiang = [
                    "Radial Roughness", "Roughness", "Melanin", "Melanin Redness", "Tint",
                    "Coat", "IOR", "Parametrization", "Hair H", "Tangent",
                ].iter().any(|k| links[i].contains_key(k));
                if is_chiang {
                    let c = col!("Color", [0.8; 3]);
                    let r_long = val!("Roughness", 0.3);
                    let r_rad = val!("Radial Roughness", 0.3);
                    let ior_h = val!("IOR", 1.55);
                    let coat_h = val!("Coat", 0.0);
                    let tint_h = col!("Tint", [1.0; 3]);
                    let h_off = val!("Hair H", 2.0);
                    let mel = val!("Melanin", 0.8);
                    let mel_r = val!("Melanin Redness", 1.0);
                    let off_a = val!("Offset", *offset);
                    let param = val!("Parametrization", 0.0);
                    let tang_h = if links[i].contains_key("Tangent") {
                        col!("Tangent", [0.0; 3])
                    } else {
                        used.insert("Tangent");
                        "vec3f(0.0)".to_string()
                    };
                    result = Some(format!("Surface({c},{r_long},{r_rad},0.0,16u,max(1.01,{ior_h}),{nrm_in},{coat_h},0.03,1.5,0.0,{tint_h},0.5,{mel},{mel_r},0.0,0.5,vec3f(1.0),{h_off},1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,{off_a},{param},0.0,1.0,1.4,vec3f(0.0),{tang_h})"));
                } else {
                    result=Some(format!("surf({},{},{},0.0,11u,{},{nrm_in})",col!("Color",[1.;3]),val!("Offset",*offset),val!("RoughnessU",0.1),val!("RoughnessV",1.0)));
                }
                String::new()
            }
            K::VolumeAbsorption{density}|K::VolumeScatter{density,..}|K::VolumePrincipled{density}=>{
                let (kind,aniso)=match n.kind{
                    K::VolumeAbsorption{..}=>(12,0.),
                    K::VolumeScatter{anisotropy,..}=>(13,anisotropy),
                    _=>(14,0.)
                };
                let d=val!("Density",*density);
                let tint=col!("Color",[1.;3]);
                if i==output || tree.links.iter().any(|l|l.from==n.id && matches!(l.to_socket.as_str(),"A"|"B")){
                    result=Some(format!("surf({tint},max({d},0.0),{},0.0,{kind}u,1.0,vec3f(0.0))",f(aniso)?));
                }
                scalar!(format!("max({d},0.0)"))
            }
            K::SubsurfaceScattering{radius}=>{
                let r=val!("Radius",*radius);
                let aniso=val!("Anisotropy",0.0);
                let sss_ior=val!("IOR",1.0);
                if i==output{
                    result=Some(format!("surf({},max({r},0.0),clamp({aniso},-0.95,0.95),0.0,15u,{sss_ior},{nrm_in})",col!("Color",[1.;3])));
                }
                scalar!(r)
            }
            K::AmbientOcclusion{distance}=>scalar!(format!("ambient(world,normal,{},rng)",f(*distance)?)),
            K::BevelNormal{radius}=>scalar!(format!("smoothstep(0.0,{},edge)",f(radius.max(1e-6))?)),
            K::NormalMap{strength} if normal_driven => {
                let c = col!("Color", [0.5, 0.5, 1.0]);
                let s = f(strength.clamp(0.0, 2.0))?;
                format!("apply_normal_map({c}, {s}, tangent, bitangent, normal)")
            }
            K::Bump{strength} if normal_driven => {
                let dist = val!("Distance", 1.0);
                let s = f(strength.clamp(0.0, 4.0))?;
                let h_idx = links[i].get("Height").copied();
                used.insert("Height");
                if let Some(hi) = h_idx {
                    let bump_img = image_map.get(tree.nodes[hi].id.as_str()).copied().or(fallback);
                    if let Ok((h0, hx, hy)) = bump_finite_diff(tree, &links, hi, bump_img) {
                        format!("apply_bump_grad({h0}, {hx}, {hy}, {s} * {dist}, tangent, bitangent, normal)")
                    } else {
                        let hv = format!("v{hi}.x");
                        format!("normalize(normal + tangent * (({hv} - 0.5) * {s} * {dist}))")
                    }
                } else {
                    "normal".to_string()
                }
            }
            // Same scalar height/strength outputs as aether_materials::ShaderNodeTree.
            K::Bump{strength}|K::NormalMap{strength}|K::Displacement{scale:strength}|K::VectorDisplacement{scale:strength}=>{
                scalar!(format!("{}*{}",val!("Height",0.),f(*strength)?))
            }
            K::PrincipledBsdf{roughness,metallic,emission_strength}=>{
                let c=link("Base Color","base".into(),&mut used);
                let cw=val!("Coat Weight",0.0);
                let cr=val!("Coat Roughness",0.03);
                let cior=val!("Coat IOR",1.5);
                let ctint=col!("Coat Tint",[1.0;3]);
                let tw=val!("Transmission Weight",0.0);
                let p_ior=val!("IOR",1.5);
                let spec_lvl=val!("Specular IOR Level",0.5);
                let sss_w=val!("Subsurface Weight",0.0);
                let sss_r=val!("Subsurface Scale",0.05);
                let sh_w=val!("Sheen Weight",0.0);
                let sh_r=val!("Sheen Roughness",0.5);
                let sh_t=col!("Sheen Tint",[1.0;3]);
                let diff_r=val!("Diffuse Roughness",0.0);
                let alpha=val!("Alpha",1.0);
                let em_col=if links[i].contains_key("Emission Color"){
                    col!("Emission Color",[1.0;3])
                }else{
                    used.insert("Emission Color");
                    "vec3f(-1.0)".to_string()
                };
                let sp_tint=col!("Specular Tint",[1.0;3]);
                let tf_thick=val!("Thin Film Thickness",0.0);
                let tf_ior=val!("Thin Film IOR",1.33);
                let sss_rad=col!("Subsurface Radius",[1.0;3]);
                let aniso=val!("Anisotropic",0.0);
                let aniso_rot=val!("Anisotropic Rotation",0.0);
                let sss_aniso=val!("Subsurface Anisotropy",0.0);
                let thin_wall=val!("Thin Wall",0.0);
                let mix_w=val!("Weight",1.0);
                let sss_ior=val!("Subsurface IOR",1.4);
                let sss_skin=val!("Subsurface Skin",0.0);
                let sss_ior_enc=format!("select(max(1.01,{sss_ior}),-max(1.01,{sss_ior}),{sss_skin}>0.5)");
                let coat_nrm=if links[i].contains_key("Coat Normal"){
                    col!("Coat Normal",[0.0;3])
                }else{
                    used.insert("Coat Normal");
                    "vec3f(0.0)".to_string()
                };
                let tang_in=if links[i].contains_key("Tangent"){
                    col!("Tangent",[0.0;3])
                }else{
                    used.insert("Tangent");
                    "vec3f(0.0)".to_string()
                };
                result=Some(format!("Surface({c},{},{},{},0u,max(1.0,{p_ior}),{nrm_in},{cw},{cr},{cior},{tw},{ctint},{spec_lvl},{sss_w},{sss_r},{sh_w},{sh_r},{sh_t},{diff_r},{alpha},{em_col},{sp_tint},{tf_thick},{tf_ior},{sss_rad},{aniso},{aniso_rot},{sss_aniso},{thin_wall},{mix_w},{sss_ior_enc},{coat_nrm},{tang_in})",val!("Roughness",*roughness),val!("Metallic",*metallic),val!("Emission Strength",*emission_strength)));
                c
            }
            K::BsdfDiffuse{roughness}|K::BsdfMetallic{roughness,..}=>{
                let c=link("Color","base".into(),&mut used);
                let metal=if let K::BsdfMetallic{metallic,..}=n.kind{metallic}else{0.};
                let kind=if matches!(n.kind,K::BsdfDiffuse{..}){6}else{0};
                result=Some(format!("surf({c},{},{},0.0,{kind}u,1.5,{nrm_in})",val!("Roughness",*roughness),f(metal)?));
                c
            }
            K::Emission{color,strength}=>{
                let c=col!("Color",*color);
                result=Some(format!("surf({c},1.0,0.0,{},1u,1.0,vec3f(0.0))",val!("Strength",*strength)));
                c
            }
            kind=>{
                let a=val!("Value",if matches!(kind,K::MathMultiply{..}|K::MathLog){1.}else{0.});
                scalar!(match kind{
                    K::MathAdd{constant}=>format!("{a}+{}",val!("Value2",*constant)),
                    K::MathSubtract{constant}=>format!("{a}-{}",val!("Value2",*constant)),
                    K::MathMultiply{constant}=>format!("{a}*{}",val!("Value2",*constant)),
                    K::MathDivide{constant}=>format!("safe_div({a},{})",val!("Value2",*constant)),
                    K::MathPower{exponent}=>format!("pow(max(0.0,{a}),{})",val!("Value2",*exponent)),
                    K::MathClamp{min,max} if min<=max=>format!("clamp({a},{},{})",f(*min)?,f(*max)?),
                    K::MathMin{constant}=>format!("min({a},{})",f(*constant)?),
                    K::MathMax{constant}=>format!("max({a},{})",f(*constant)?),
                    K::MathAtan2=>format!("atan2({a},{})",val!("Value2",1.)),
                    K::MathModulo{divisor}=>format!("fract(safe_div({a},{d}))*{d}",d=f(divisor.abs())?),
                    K::MathSnap{increment} if increment.abs()>1e-6=>format!("floor({a}/{s})*{s}",s=f(*increment)?),
                    K::MathSnap{..}=>a,
                    K::MathPingPong{scale}=>format!("{s}-abs(fract(safe_div({a},2.0*{s}))*2.0*{s}-{s})",s=f(scale.abs())?),
                    K::MathSine=>format!("sin({a})"),K::MathCosine=>format!("cos({a})"),K::MathTan=>format!("tan({a})"),
                    K::MathFloor=>format!("floor({a})"),K::MathCeil=>format!("ceil({a})"),K::MathRound=>format!("sign({a})*floor(abs({a})+0.5)"),
                    K::MathLog=>format!("log(max(1e-6,{a}))"),K::MathSqrt=>format!("sqrt(max(0.0,{a}))"),K::MathExp=>format!("exp({a})"),
                    K::MathAbs=>format!("abs({a})"),K::MathNegate=>format!("-{a}"),K::MathFract=>format!("fract({a})"),K::MathSign=>format!("sign({a})"),
                    K::MathRadians=>format!("radians({a})"),K::MathDegrees=>format!("degrees({a})"),
                    K::MathSmoothstep{edge0,edge1} if edge1>edge0=>format!("smoothstep({},{},{a})",f(*edge0)?,f(*edge1)?),
                    K::MapRange{from_min,from_max,to_min,to_max}=>format!("{}+({a}-{})*{}",f(*to_min)?,f(*from_min)?,f((to_max-to_min)/(from_max-from_min).max(1e-6))?),
                    K::Squeeze{width,center}=>format!("1.0/(1.0+exp(-({a}-{})*{}))",f(*center)?,f(*width)?),
                    _=>return Err(format!("Unsupported GPU node: {kind:?}"))
                })
            }
        };
        if links[i].keys().any(|k| !used.contains(k)) {
            return Err(format!("Unknown socket on {}", n.id));
        }
        if i == output {
            code.push_str(&format!(
                "return {};\n",
                result.ok_or("Expected surface output")?
            ));
        } else if let Some(surface) = result {
            surfaces.insert(i);
            code.push_str(&format!("let s{i}={surface};\n"));
        } else if scalar {
            code.push_str(&format!("let v{i}=vec3f({expr});\n"))
        } else {
            code.push_str(&format!("let v{i}={expr};\n"))
        }
    }
    Ok(code)
}

fn eval_scalar_at_pos(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    idx: usize,
    image: Option<(usize, u32, u32)>,
    world_expr: &str,
    uv_expr: &str,
    depth: usize,
) -> Result<String, String> {
    if depth > 16 {
        return Err("Bump subgraph too deep".into());
    }
    let n = &tree.nodes[idx];
    let vec_in = |links: &[BTreeMap<&str, usize>]| -> Result<String, String> {
        if let Some(&src) = links[idx].get("Vector") {
            eval_vec_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)
        } else {
            Ok(world_expr.to_string())
        }
    };
    let val_in = |name: &str, def: f32| -> Result<String, String> {
        if let Some(&src) = links[idx].get(name) {
            eval_scalar_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)
        } else {
            f(def)
        }
    };
    Ok(match &n.kind {
        K::ValueFloat { value } => f(*value)?,
        K::TexNoise { scale } => format!("noise3({}*{})", vec_in(links)?, f(*scale as f32)?),
        K::TexVoronoi { scale } => format!("voronoi({}*{})", vec_in(links)?, f(*scale as f32)?),
        K::TexGradient => format!("clamp(({}).x,0.0,1.0)", vec_in(links)?),
        K::TexChecker { scale } => format!(
            "select(0.0,1.0,i32(dot(floor({}*{}),vec3f(1.0)))%2==0)",
            vec_in(links)?,
            f(*scale as f32)?
        ),
        K::TexWave { scale, distortion } => format!(
            "0.5+0.5*sin(({q}).x*{s}*3.14159265+noise3({q}*{s})*{})",
            f(*distortion as f32)?,
            q = vec_in(links)?,
            s = f(*scale as f32)?
        ),
        K::TexImage { tint } => {
            let (at, w, h) = image.ok_or("Missing bump texture binding")?;
            let coord = if links[idx].contains_key("Vector") {
                format!("({}).xy", vec_in(links)?)
            } else {
                uv_expr.to_string()
            };
            format!("dot(sample_tex_rgb({coord},{at}u,{w}u,{h}u)*{},vec3f(0.2126,0.7152,0.0722))", rgb(*tint)?)
        }
        K::SeparateXyz { axis } => format!("({})[{}]", vec_in(links)?, axis.min(&2)),
        K::MathAdd { constant } => format!("({}+{})", val_in("Value", 0.0)?, val_in("Value2", *constant)?),
        K::MathSubtract { constant } => format!("({}-{})", val_in("Value", 0.0)?, val_in("Value2", *constant)?),
        K::MathMultiply { constant } => format!("({}*{})", val_in("Value", 1.0)?, val_in("Value2", *constant)?),
        K::MathSine => format!("sin({})", val_in("Value", 0.0)?),
        K::MathCosine => format!("cos({})", val_in("Value", 0.0)?),
        _ => return Err("Unsupported bump height node".into()),
    })
}

fn eval_vec_at_pos(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    idx: usize,
    image: Option<(usize, u32, u32)>,
    world_expr: &str,
    uv_expr: &str,
    depth: usize,
) -> Result<String, String> {
    if depth > 16 {
        return Err("Bump vector subgraph too deep".into());
    }
    let n = &tree.nodes[idx];
    Ok(match &n.kind {
        K::TexCoordObject => world_expr.to_string(),
        K::UvMap => format!("vec3f({uv_expr},0.0)"),
        K::Mapping { offset, scale } => {
            let q = if let Some(&src) = links[idx].get("Vector") {
                eval_vec_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)?
            } else {
                world_expr.to_string()
            };
            format!("({q}*{}+{})", rgb(scale.map(|x| x as f32))?, rgb(offset.map(|x| x as f32))?)
        }
        _ => {
            let s = eval_scalar_at_pos(tree, links, idx, image, world_expr, uv_expr, depth + 1)?;
            format!("vec3f({s})")
        }
    })
}

fn bump_finite_diff(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    h_idx: usize,
    image: Option<(usize, u32, u32)>,
) -> Result<(String, String, String), String> {
    let h0 = eval_scalar_at_pos(tree, links, h_idx, image, "world", "uv", 0)?;
    let hx = eval_scalar_at_pos(tree, links, h_idx, image, "(world+tangent*0.004)", "(uv+vec2f(0.004,0.0))", 0)?;
    let hy = eval_scalar_at_pos(tree, links, h_idx, image, "(world+bitangent*0.004)", "(uv+vec2f(0.0,0.004))", 0)?;
    Ok((h0, hx, hy))
}

fn compile_shader_trees(
    objects: &[GpuPathTraceObject<'_>],
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<(String, Vec<u8>), String> {
    if trees.len() != objects.len()
        || trees.len() > 256
        || (!images.is_empty() && images.len() != trees.len())
    {
        return Err("Expected one tree and optional image per object".into());
    }
    let mut atlas = vec![0; 4];
    let mut code = String::from("switch id {\n");
    for (i, tree) in trees.iter().enumerate() {
        let mut rect = None;
        if let Some(Some(t)) = images.get(i) {
            let n = u64::from(t.width) * u64::from(t.height);
            if n == 0
                || n > 33554431
                || n * 4 != t.rgba8.len() as u64
                || atlas.len() + t.rgba8.len() > 128 << 20
            {
                return Err("Invalid shader texture".into());
            }
            rect = Some((atlas.len() / 4, t.width, t.height));
            atlas.extend_from_slice(t.rgba8);
        }
        code.push_str(&format!("case {i}u: {{ {} }}\n", compile_tree(tree, rect)?));
    }
    code.push_str("default:{return opaque(base,defaults.x,defaults.y,defaults.z);} }");
    Ok((code, atlas))
}

/// One shader tree per object. Images bind by object index. No CPU fallback.
pub fn render_gpu_shader_trees(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<Vec<u8>, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    render_program(objects, cfg, volume, code, atlas, images.len(), trees.len())
}

/// Same as `render_gpu_shader_trees`, extracting unclamped linear HDR RGB, alpha, albedo, and normal planes.
pub fn render_gpu_shader_trees_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    render_program_hdr(objects, cfg, volume, code, atlas, images.len(), trees.len())
}

fn extract_emissive_radiances(trees: &[ShaderNodeTree]) -> Vec<Option<[f32; 3]>> {
    trees
        .iter()
        .map(|tree| {
            let out_id = tree.output_node.as_deref()?;
            let out = tree.nodes.iter().find(|n| n.id == out_id)?;
            let K::Emission { color, strength } = out.kind else { return None };
            let mut c = color;
            let mut s = strength;
            for l in tree.links.iter().filter(|l| l.to == out.id) {
                let src = tree.nodes.iter().find(|n| n.id == l.from)?;
                match (l.to_socket.as_str(), &src.kind) {
                    ("Color", K::RgbConstant { rgb }) => c = *rgb,
                    ("Strength", K::ValueFloat { value }) => s = *value,
                    _ => return None,
                }
            }
            let le = [c[0] * s, c[1] * s, c[2] * s];
            (le.iter().all(|v| v.is_finite() && *v >= 0.0) && (le[0] > 0.0 || le[1] > 0.0 || le[2] > 0.0)).then_some(le)
        })
        .collect()
}

/// Same as `render_gpu_shader_trees_hdr`, disabling the default procedural sky so missed rays
/// return pure black `[0, 0, 0]` (matches a Blender World with `Strength = 0.0`).
pub fn render_gpu_shader_trees_hdr_black_world(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    render_gpu_shader_trees_hdr_lights(objects, cfg, volume, trees, images, &[], true)
}

/// Render shader trees with explicit analytic Cycles `Point`, `Spot`, and `AreaRect` lights.
pub fn render_gpu_shader_trees_hdr_lights(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_lights(objects, cfg, volume, code, atlas, images.len(), trees.len(), black_world, Some(&emitters), lights)
}

/// Render shader trees with an equirectangular HDRI world environment (`@binding(9) env_tex`) and analytic lights.
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_shader_trees_hdr_env(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_env(objects, cfg, volume, code, atlas, images.len(), trees.len(), false, Some(&emitters), lights, env)
}

/// Render shader trees with full heterogeneous 3D volume options (HG anisotropy, `VolumeAbsorption` mode),
/// analytic lights (`Point`/`Spot`/`AreaRect`), and optional HDRI world environment.
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_shader_trees_hdr_volume_ex(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    vol_opts: GpuVolumeOptions,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_vol_ex(objects, cfg, volume, vol_opts, code, atlas, images.len(), trees.len(), black_world, Some(&emitters), lights, env)
}

/// Compile shader trees where each object may bind multiple named `TexImage` nodes (`node_id -> texture`).
pub fn compile_shader_trees_multi_image(
    objects: &[GpuPathTraceObject<'_>],
    trees: &[ShaderNodeTree],
    image_bindings: &[BTreeMap<String, GpuTexture<'_>>],
) -> Result<(String, Vec<u8>, usize), String> {
    if trees.len() != objects.len() || trees.len() > 256 || image_bindings.len() != trees.len() {
        return Err("Expected one tree and binding map per object".into());
    }
    let mut atlas = vec![0; 4];
    let mut count = 0usize;
    let mut code = String::from("switch id {\n");
    for (i, tree) in trees.iter().enumerate() {
        let mut rect_map: BTreeMap<&str, (usize, u32, u32)> = BTreeMap::new();
        for (node_id, t) in &image_bindings[i] {
            let n = u64::from(t.width) * u64::from(t.height);
            if n == 0
                || n > 33554431
                || n * 4 != t.rgba8.len() as u64
                || atlas.len() + t.rgba8.len() > 128 << 20
            {
                return Err("Invalid shader texture".into());
            }
            rect_map.insert(node_id.as_str(), (atlas.len() / 4, t.width, t.height));
            atlas.extend_from_slice(t.rgba8);
            count += 1;
        }
        let fallback = rect_map.values().next().copied();
        code.push_str(&format!("case {i}u: {{ {} }}\n", compile_tree_multi(tree, &rect_map, fallback)?));
    }
    code.push_str("default:{return opaque(base,defaults.x,defaults.y,defaults.z);} }");
    Ok((code, atlas, count))
}

/// Render shader trees with multiple distinct `TexImage` textures bound per object on Vulkan GPU.
pub fn render_gpu_shader_trees_multi_image(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    image_bindings: &[BTreeMap<String, GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas, count) = compile_shader_trees_multi_image(objects, trees, image_bindings)?;
    render_program_hdr(objects, cfg, volume, code, atlas, count, trees.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_materials::{ShaderLink, ShaderNode};
    fn test_tree(kind: K) -> ShaderNodeTree {
        let mut tree = ShaderNodeTree::default();
        let mut node = |id: &str, kind| {
            tree.nodes.push(ShaderNode {
                id: id.into(),
                kind,
            })
        };
        let mut link = |from: &str, to: &str, s: &str| {
            tree.links.push(ShaderLink {
                from: from.into(),
                to: to.into(),
                to_socket: s.into(),
            })
        };
        let mut output = "main";
        match kind {
            K::MixShader { .. } | K::AddShader => {
                node(
                    "first",
                    K::Emission {
                        color: [0.5; 3],
                        strength: 1.,
                    },
                );
                node("second", K::BsdfDiffuse { roughness: 0.6 });
                link("first", "main", "A");
                link("second", "main", "B");
            }
            K::PrincipledBsdf { .. }
            | K::Emission { .. }
            | K::BsdfDiffuse { .. }
            | K::BsdfGlass { .. }
            | K::BsdfMetallic { .. }
            | K::BsdfRefraction { .. }
            | K::BsdfTranslucent { .. }
            | K::BsdfTransparent
            | K::BsdfSheen { .. }
            | K::BsdfToon { .. }
            | K::BsdfAnisotropic { .. }
            | K::BsdfHair { .. }
            | K::Holdout
            | K::Background { .. }
            | K::VolumeAbsorption { .. }
            | K::VolumeScatter { .. }
            | K::VolumePrincipled { .. }
            | K::SubsurfaceScattering { .. } => {}
            _ => {
                node(
                    "surface",
                    K::Emission {
                        color: [1.; 3],
                        strength: 1.,
                    },
                );
                link("main", "surface", "Color");
                output = "surface";
            }
        }
        node("main", kind);
        tree.output_node = Some(output.into());
        tree
    }
    #[test]
    fn validate_shader_node_variants() {
        let variants = [
            K::TexCoordObject,
            K::Mapping {offset:[0.;3],scale:[1.;3]},
            K::TexNoise { scale: 0.5 },
            K::TexVoronoi { scale: 0.5 },
            K::TexChecker { scale: 0.5 },
            K::ColorRamp {
                stops: vec![(0.0, [0.; 3]), (1.0, [1.; 3])],
            },
            K::MixColor {
                factor: 0.5,
                a: [0.4, 0.5, 0.6],
                b: [0.4, 0.5, 0.6],
            },
            K::PrincipledBsdf {
                metallic: 0.5,
                roughness: 0.5,
                emission_strength: 0.5,
            },
            K::TexWave {
                scale: 0.5,
                distortion: 0.5,
            },
            K::TexGradient,
            K::TexBrick {
                scale: 0.5,
                mortar_size: 0.5,
                color1: [0.4, 0.5, 0.6],
                color2: [0.4, 0.5, 0.6],
                mortar_color: [0.4, 0.5, 0.6],
            },
            K::TexWhiteNoise,
            K::MathAdd { constant: 0.5 },
            K::MathMultiply { constant: 0.5 },
            K::MathClamp { min: 0., max: 1. },
            K::MapRange {
                from_min: 0.,
                from_max: 1.,
                to_min: 0.5,
                to_max: 0.5,
            },
            K::Invert,
            K::HueSaturation {
                hue_shift: 0.5,
                sat: 0.5,
                val: 0.5,
            },
            K::BrightContrast {
                bright: 0.5,
                contrast: 0.5,
            },
            K::Gamma { gamma: 0.5 },
            K::CombineColor {
                r: 0.5,
                g: 0.5,
                b: 0.5,
            },
            K::Emission {
                color: [0.4, 0.5, 0.6],
                strength: 0.5,
            },
            K::RgbConstant {
                rgb: [0.4, 0.5, 0.6],
            },
            K::Blackbody {
                temperature_k: 5500.,
            },
            K::MathSubtract { constant: 0.5 },
            K::MathDivide { constant: 0.5 },
            K::MathPower { exponent: 0.5 },
            K::MathSine,
            K::MathCosine,
            K::MathAbs,
            K::MathModulo { divisor: 0.5 },
            K::SeparateColor { channel: 1 },
            K::MixFloat {
                factor: 0.5,
                a: 0.5,
                b: 0.5,
            },
            K::Fresnel { ior: 1.5 },
            K::Wavelength { nm: 480. },
            K::ValueFloat { value: 0.5 },
            K::MathMin { constant: 0.5 },
            K::MathMax { constant: 0.5 },
            K::MathFloor,
            K::MathCeil,
            K::MathRound,
            K::MathSqrt,
            K::MathLog,
            K::MathExp,
            K::MathNegate,
            K::MathSmoothstep {
                edge0: 0.,
                edge1: 1.,
            },
            K::SeparateXyz { axis: 1 },
            K::CombineXyz {
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
            K::RgbToBw,
            K::LayerWeight { blend: 0.5 },
            K::Squeeze {
                width: 0.5,
                center: 0.5,
            },
            K::MathFract,
            K::MathSign,
            K::MathAtan2,
            K::MathTan,
            K::MathDegrees,
            K::MathRadians,
            K::MathSnap { increment: 0.5 },
            K::MathPingPong { scale: 0.5 },
            K::TexGabor {
                scale: 0.5,
                orientation: 0.5,
            },
            K::TexMagic {
                scale: 0.5,
                depth: 1,
            },
            K::TexSky { elevation_rad: 0.5 },
            K::TexEnvironment { exposure: 0.5 },
            K::TexImage {
                tint: [0.4, 0.5, 0.6],
            },
            K::TexIes { strength: 0.5 },
            K::BsdfDiffuse { roughness: 0.5 },
            K::BsdfGlass {
                ior: 1.5,
                roughness: 0.5,
            },
            K::BsdfMetallic {
                metallic: 0.5,
                roughness: 0.5,
            },
            K::BsdfRefraction { ior: 1.5 },
            K::BsdfTranslucent {
                color: [0.4, 0.5, 0.6],
            },
            K::BsdfTransparent,
            K::BsdfSheen { roughness: 0.5 },
            K::BsdfToon { size: 0.5 },
            K::BsdfAnisotropic { anisotropy: 0.5 },
            K::BsdfHair { offset: 0.5 },
            K::SubsurfaceScattering { radius: 0.5 },
            K::Holdout,
            K::Background { strength: 0.5 },
            K::AddShader,
            K::MixShader { factor: 0.5 },
            K::VolumeAbsorption { density: 0.5 },
            K::VolumeScatter {
                density: 0.5,
                anisotropy: 0.5,
            },
            K::VolumePrincipled { density: 0.5 },
            K::AmbientOcclusion { distance: 0.5 },
            K::BevelNormal { radius: 0.5 },
            K::Bump { strength: 0.5 },
            K::NormalMap { strength: 0.5 },
            K::Displacement { scale: 0.5 },
            K::VectorDisplacement { scale: 0.5 },
            K::VectorMathDot,
            K::VectorMathCross,
            K::VectorMathNormalize,
            K::VectorMathLength,
            K::VectorRotate { angle_rad: 0.5 },
            K::VectorTransform,
            K::RadialTiling { sides: 0.5 },
            K::LightFalloff { smooth: 0.5 },
            K::UvMap,
            K::VertexColor {
                color: [0.4, 0.5, 0.6],
            },
            K::Wireframe { size: 0.5 },
        ];
        let mut program = String::from("switch id {");
        for (i, k) in variants.into_iter().enumerate() {
            let code = compile_tree(&test_tree(k), Some((1, 1, 1))).unwrap();
            program.push_str(&format!("case {i}u:{{ {code} }}\n"));
        }
        program.push_str("default:{return opaque(base,0.0,0.0,0.0);} }");
        let source = PATHTRACE_WGSL.replace("// COLOR_GRAPH", &program) + HELPERS;
        let module = w::naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        w::naga::valid::Validator::new(
            w::naga::valid::ValidationFlags::all(),
            w::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }
    #[test]
    fn invalid_shader_graphs_fail_closed() {
        let mut graph = test_tree(K::Invert);
        graph.links.push(ShaderLink {
            from: "main".into(),
            to: "main".into(),
            to_socket: "Color".into(),
        });
        assert!(compile_tree(&graph, None).is_err());
        graph.links.clear();
        graph.links.push(ShaderLink {
            from: "main".into(),
            to: "surface".into(),
            to_socket: "Unknown".into(),
        });
        assert!(compile_tree(&graph, None).is_err());
    }

    #[test]
    fn multi_image_per_object_binds_distinct_atlas_rects() {
        let mut tree = ShaderNodeTree::default();
        tree.nodes.push(ShaderNode { id: "tex_albedo".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "tex_rough".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "bsdf".into(), kind: K::PrincipledBsdf { metallic: 0.0, roughness: 0.5, emission_strength: 0.0 } });
        tree.links.push(ShaderLink { from: "tex_albedo".into(), to: "bsdf".into(), to_socket: "Base Color".into() });
        tree.links.push(ShaderLink { from: "tex_rough".into(), to: "bsdf".into(), to_socket: "Roughness".into() });
        tree.output_node = Some("bsdf".into());
        let mut map = BTreeMap::new();
        map.insert("tex_albedo", (1usize, 1u32, 1u32));
        map.insert("tex_rough", (2usize, 1u32, 1u32));
        let wgsl = compile_tree_multi(&tree, &map, None).unwrap();
        assert!(wgsl.contains("sample_tex_rgb(uv,1u,1u,1u)"));
        assert!(wgsl.contains("sample_tex_rgb(uv,2u,1u,1u)"));
        let source = PATHTRACE_WGSL.replace("// COLOR_GRAPH", &format!("switch id {{ case 0u:{{ {wgsl} }} default:{{ return opaque(base,0.0,0.0,0.0); }} }}")) + HELPERS;
        let module = w::naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        w::naga::valid::Validator::new(
            w::naga::valid::ValidationFlags::all(),
            w::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }

    #[test]
    fn multi_image_per_object_renders_on_vulkan() {
        let mut quad = aether_geometry::Mesh::new(
            "Q",
            vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
            vec![aether_geometry::Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        quad.uv_layers.push(aether_geometry::UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
        });
        let objs = [GpuPathTraceObject { mesh: &quad, albedo: [0.0, 0.0, 0.0], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
        let mut tree = ShaderNodeTree::default();
        tree.nodes.push(ShaderNode { id: "tex_albedo".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "tex_emit".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "bsdf".into(), kind: K::PrincipledBsdf { metallic: 0.0, roughness: 1.0, emission_strength: 2.0 } });
        tree.nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [0.0; 3], strength: 2.0 } });
        tree.nodes.push(ShaderNode { id: "add".into(), kind: K::AddShader });
        tree.links.push(ShaderLink { from: "tex_albedo".into(), to: "bsdf".into(), to_socket: "Base Color".into() });
        tree.links.push(ShaderLink { from: "tex_emit".into(), to: "em".into(), to_socket: "Color".into() });
        tree.links.push(ShaderLink { from: "bsdf".into(), to: "add".into(), to_socket: "A".into() });
        tree.links.push(ShaderLink { from: "em".into(), to: "add".into(), to_socket: "B".into() });
        tree.output_node = Some("add".into());
        let red_px = [255u8, 0, 0, 255];
        let blue_px = [0u8, 0, 255, 255];
        let mut bindings = BTreeMap::new();
        bindings.insert("tex_albedo".into(), GpuTexture { width: 1, height: 1, rgba8: &red_px });
        bindings.insert("tex_emit".into(), GpuTexture { width: 1, height: 1, rgba8: &blue_px });
        let cfg = GpuPathTraceConfig {
            width: 16, height: 16, samples_per_pixel: 2, max_bounces: 1, seed: 3,
            cam_pos: [0.0, 0.0, 4.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let hdr = render_gpu_shader_trees_multi_image(&objs, &cfg, None, &[tree], &[bindings]).unwrap();
        let mid = hdr.color[8 * 16 + 8];
        let mid_alb = hdr.albedo[8 * 16 + 8];
        assert!((mid_alb[0] - 0.5).abs() < 0.05 && mid_alb[1] < 0.05 && (mid_alb[2] - 0.5).abs() < 0.05, "both distinct textures (red + blue) must mix on same object: {mid_alb:?}");
        assert!(mid[0] > 0.9 && mid[2] > 0.9, "both red and blue emissions must arrive on same object: {mid:?}");
    }
}

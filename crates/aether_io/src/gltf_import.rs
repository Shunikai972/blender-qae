//! Pure-Rust glTF 2.0 binary (`.glb`) full-scene importer:
//! multi-node hierarchy (`translation`/`rotation`/`scale` or `matrix`), multi-primitive meshes,
//! `POSITION`, `NORMAL`, `TEXCOORD_0`, `UNSIGNED_BYTE`/`UNSIGNED_SHORT`/`UNSIGNED_INT` indices,
//! and PBR `pbrMetallicRoughness` materials.

use aether_core::AetherError;
use aether_geometry::{AttributeValues,CustomAttribute,Face, Mesh, ShapeKey, UvLayer};
use aether_math::Mat4;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct GlbImage {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlbTextureTransform {
    pub offset: [f32; 2],
    pub rotation: f32,
    pub scale: [f32; 2],
    pub tex_coord: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GlbPunctualLight {
    pub name: String,
    pub kind: String,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: Option<f32>,
    pub inner_cone_angle: f32,
    pub outer_cone_angle: f32,
    pub world_matrix: Mat4,
}

#[derive(Debug, Clone)]
pub struct GlbMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_image_index: Option<usize>,
    pub emissive_factor: [f32; 3],
    pub emissive_strength: f32,
    pub clearcoat_factor: f32,
    pub clearcoat_roughness_factor: f32,
    pub transmission_factor: f32,
    pub ior: f32,
    pub base_color_tex_transform: Option<GlbTextureTransform>,
}

#[derive(Debug, Clone)]
pub struct GlbSkin {
    pub name: String,
    pub joint_names: Vec<String>,
    pub joint_parents: Vec<Option<usize>>,
    pub joint_local_matrices: Vec<Mat4>,
    pub inverse_bind_matrices: Vec<Mat4>,
}

#[derive(Debug, Clone)]
pub struct GlbAnimChannel {
    pub node_index: usize,
    pub node_name: String,
    pub path: String,
    pub interpolation: String,
    pub times: Vec<f32>,
    /// Flat values: 3 floats per key for `translation`/`scale`, 4 floats `[qx,qy,qz,qw]` per key for `rotation`.
    pub values: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct GlbAnimation {
    pub name: String,
    pub channels: Vec<GlbAnimChannel>,
}

#[derive(Debug, Clone)]
pub struct GlbSceneObject {
    pub name: String,
    pub mesh: Mesh,
    pub world_matrix: Mat4,
    pub material_indices: Vec<usize>,
    pub skin_index: Option<usize>,
    pub joint_indices: Vec<[u16; 4]>,
    pub joint_weights: Vec<[f32; 4]>,
}

#[derive(Debug, Clone)]
pub struct GlbScene {
    pub objects: Vec<GlbSceneObject>,
    pub materials: Vec<GlbMaterial>,
    pub images: Vec<GlbImage>,
    pub skins: Vec<GlbSkin>,
    pub animations: Vec<GlbAnimation>,
    pub lights: Vec<GlbPunctualLight>,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
}

fn accessor_error(msg:&str)->AetherError{AetherError::ParseError(msg.into())}
fn num(v:&Value,key:&str)->Result<usize,AetherError>{
    v.get(key).and_then(|v|v.as_u64()).and_then(|x|usize::try_from(x).ok()).ok_or_else(||accessor_error(key))
}
fn offset(v:&Value)->Result<usize,AetherError>{if v.get("byteOffset").is_some(){num(v,"byteOffset")}else{Ok(0)}}
fn view_data<'a>(doc:&Value,bin:&'a[u8],ref_:&Value,width:usize,count:usize,strided:bool)->Result<(&'a[u8],usize),AetherError>{
    let id=num(ref_,"bufferView")?;
    let bv=doc.get("bufferViews").and_then(|v|v.get(id)).ok_or_else(||accessor_error("Missing bufferView"))?;
    if num(bv,"buffer")?!=0{return Err(accessor_error("Only embedded GLB buffers supported"));}
    let base=offset(bv)?;let len=num(bv,"byteLength")?;let off=offset(ref_)?;
    let stride=if bv.get("byteStride").is_some(){if !strided{return Err(accessor_error("Sparse data cannot have byteStride"));}num(bv,"byteStride")?}else{width};
    if stride<width{return Err(accessor_error("Stride less than element size"));}
    let end=base.checked_add(len).ok_or_else(||accessor_error("View overflow"))?;
    let volume=if count==0{0}else{(count-1).checked_mul(stride).and_then(|n|n.checked_add(width)).ok_or_else(||accessor_error("Accessor overflow"))?};
    let stop=off.checked_add(volume).ok_or_else(||accessor_error("View range overflow"))?;
    if stop>len||end>bin.len(){return Err(accessor_error("Accessor outside bufferView"));}
    Ok((&bin[base+off..base+stop],stride))
}
fn read_accessor_bytes<'a>(doc: &Value, bin: &'a [u8], acc_idx: usize) -> Result<(std::borrow::Cow<'a,[u8]>, usize, usize, u64), AetherError> {
    use std::borrow::Cow;
    let acc=doc.get("accessors").and_then(|v|v.get(acc_idx)).ok_or_else(||accessor_error("Missing accessor"))?;
    let count=num(acc,"count")?;let ty=num(acc,"componentType")? as u64;
    let comps=match acc.get("type").and_then(Value::as_str){Some("SCALAR")=>1,Some("VEC2")=>2,Some("VEC3")=>3,Some("VEC4")=>4,Some("MAT4")=>16,
        _=>return Err(accessor_error("Unsupported accessor element type"))};
    let elem=match ty{5120|5121=>1,5122|5123=>2,5125|5126=>4,_=>return Err(accessor_error("Unsupported componentType"))};
    let width=comps*elem;
    let volume=count.checked_mul(width).ok_or_else(||accessor_error("Accessor count overflow"))?;
    if volume>512*1024*1024{return Err(accessor_error("Accessor exceeds bounded working set"));}
    let base=if acc.get("bufferView").is_some(){Some(view_data(doc,bin,acc,width,count,true)?)}else{None};
    if let Some((raw,stride))=base{if acc.get("sparse").is_none(){return Ok((Cow::Borrowed(raw),count,stride,ty));}}
    let mut data=vec![0u8;volume];
    if let Some((raw,stride))=base{for (i,d) in data.chunks_exact_mut(width).enumerate(){d.copy_from_slice(&raw[i*stride..i*stride+width]);}}
    if let Some(sparse)=acc.get("sparse"){
        let n=num(sparse,"count")?;if n==0||n>count{return Err(accessor_error("Invalid sparse count"));}
        let idx=sparse.get("indices").ok_or_else(||accessor_error("Missing sparse indices"))?;
        let ix_width=match num(idx,"componentType")?{5121=>1,5123=>2,5125=>4,_=>return Err(accessor_error("Invalid sparse index type"))};
        let (ix,_)=view_data(doc,bin,idx,ix_width,n,false)?;
        let (values,_)=view_data(doc,bin,sparse.get("values").ok_or_else(||accessor_error("Missing sparse values"))?,width,n,false)?;
        let mut last=None;
        for (i,b) in ix.chunks_exact(ix_width).enumerate(){
            let index=match ix_width{1=>usize::from(b[0]),2=>usize::from(u16::from_le_bytes(b.try_into().unwrap())),_=>u32::from_le_bytes(b.try_into().unwrap()) as usize};
            if index>=count||last.is_some_and(|p|p>=index){return Err(accessor_error("Sparse indices must increase and stay in bounds"));}
            data[index*width..(index+1)*width].copy_from_slice(&values[i*width..(i+1)*width]);last=Some(index);
        }
    }
    Ok((Cow::Owned(data),count,width,ty))
}
fn read_float_components(doc:&Value,bin:&[u8],acc_idx:usize,comps:usize,normalized_allowed:bool)->Result<Vec<f32>,AetherError>{
    read_float_components_mode(doc,bin,acc_idx,comps,normalized_allowed,false)
}
fn read_float_components_mode(doc:&Value,bin:&[u8],acc_idx:usize,comps:usize,normalized_allowed:bool,raw_allowed:bool)->Result<Vec<f32>,AetherError>{
    let acc=doc.get("accessors").and_then(|v|v.get(acc_idx)).ok_or_else(||accessor_error("Missing accessor"))?;
    let actual=match acc.get("type").and_then(Value::as_str){Some("SCALAR")=>1,Some("VEC2")=>2,Some("VEC3")=>3,Some("VEC4")=>4,Some("MAT4")=>16,_=>return Err(accessor_error("Unsupported accessor type"))};
    if actual!=comps{return Err(accessor_error("Unexpected accessor cardinality"));}
    let (b,count,stride,ty)=read_accessor_bytes(doc,bin,acc_idx)?;
    let norm=match acc.get("normalized") {
        None => false,
        Some(Value::Bool(v)) => *v,
        _ => return Err(accessor_error("Expected boolean normalized accessor flag")),
    };
    let allowed=(norm&&normalized_allowed)||(!norm&&raw_allowed);
    let sz=match ty{5126 if !norm=>4,5120|5121 if allowed=>1,5122|5123 if allowed=>2,_=>return Err(accessor_error("Expected supported floating or integer accessor"))};
    let mut out=Vec::with_capacity(count*comps);
    for i in 0..count{for j in 0..comps{
        let at=i*stride+j*sz;let c=&b[at..at+sz];
        let x=match ty{
            5126=>f32::from_le_bytes(c.try_into().unwrap()),
            5120=>{let v=c[0] as i8 as f32;if norm{(v/127.).max(-1.)}else{v}},
            5121=>{let v=c[0] as f32;if norm{v/255.}else{v}},
            5122=>{let v=i16::from_le_bytes(c.try_into().unwrap()) as f32;if norm{(v/32767.).max(-1.)}else{v}},
            5123=>{let v=u16::from_le_bytes(c.try_into().unwrap()) as f32;if norm{v/65535.}else{v}},
            _=>unreachable!()};
        if !x.is_finite(){return Err(accessor_error("Nonfinite accessor component"));}
        out.push(x);
    }}
    Ok(out)
}

// KHR_mesh_quantization: explicitly required extension; geometry is decoded in source
// coordinate space. Existing node/bind transforms carry position dequantization.
// https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_mesh_quantization
fn quantized(doc:&Value)->bool{
    doc.get("extensionsRequired").and_then(Value::as_array).is_some_and(|a|a.iter().any(|v|v.as_str()==Some("KHR_mesh_quantization")))
}
fn descriptor(doc:&Value,idx:usize)->Result<(usize,bool,usize),AetherError>{
    let a=doc.get("accessors").and_then(|v|v.get(idx)).ok_or_else(||accessor_error("Missing mesh accessor"))?;
    let comps=match a.get("type").and_then(Value::as_str){Some("VEC2")=>2,Some("VEC3")=>3,Some("VEC4")=>4,
        _=>return Err(accessor_error("Unexpected mesh accessor cardinality"))};
    Ok((num(a,"componentType")?,a.get("normalized").and_then(Value::as_bool).unwrap_or(false),comps))
}
fn read_f32_vec2(doc:&Value,bin:&[u8],acc_idx:usize)->Result<Vec<[f32;2]>,AetherError>{
    let(ty,norm,c)=descriptor(doc,acc_idx)?;
    if c!=2||!(ty==5126&&!norm||matches!(ty,5121|5123)&&norm||quantized(doc)&&matches!(ty,5120..=5123)){
        return Err(accessor_error("Invalid TEXCOORD accessor (quantization extension required for raw/signed integers)"));
    }
    Ok(read_float_components_mode(doc,bin,acc_idx,2,true,quantized(doc))?.chunks_exact(2).map(|p|[p[0],p[1]]).collect())
}
fn geom_vec3(doc:&Value,bin:&[u8],idx:usize,morph:bool)->Result<Vec<[f64;3]>,AetherError>{
    let(ty,norm,c)=descriptor(doc,idx)?;
    if c!=3||!(ty==5126&&!norm||quantized(doc)&&matches!(ty,5120..=5123)&&(!morph||matches!(ty,5120|5122))){
        return Err(accessor_error("Invalid POSITION accessor (quantization extension required for integer positions/morphs)"));
    }
    Ok(read_float_components_mode(doc,bin,idx,3,quantized(doc),quantized(doc))?.chunks_exact(3).map(|p|[p[0] as f64,p[1] as f64,p[2] as f64]).collect())
}
fn read_f32_vec3(doc:&Value,bin:&[u8],acc_idx:usize)->Result<Vec<[f64;3]>,AetherError>{
    geom_vec3(doc,bin,acc_idx,false)
}
fn normal_or_tangent(doc:&Value,bin:&[u8],idx:usize,comps:usize)->Result<Vec<f32>,AetherError>{
    let(ty,norm,c)=descriptor(doc,idx)?;
    if c!=comps||!(ty==5126&&!norm||quantized(doc)&&norm&&matches!(ty,5120|5122)){
        return Err(accessor_error("Invalid normal/tangent accessor type"));
    }
    let mut a=read_float_components(doc,bin,idx,comps,quantized(doc))?;
    for p in a.chunks_exact_mut(comps){
        let n=(p[0]*p[0]+p[1]*p[1]+p[2]*p[2]).sqrt();
        if n<=0.||!n.is_finite(){return Err(accessor_error("Invalid zero mesh normal/tangent"));}
        for v in &mut p[..3]{*v/=n;}
        if comps==4&&p[3].abs()!=1.{return Err(accessor_error("Invalid tangent handedness"));}
    }
    Ok(a)
}
fn read_vertex_colors(doc:&Value,bin:&[u8],idx:usize)->Result<Vec<[f32;4]>,AetherError>{
    let(ty,norm,c)=descriptor(doc,idx)?;
    if !matches!(c,3|4)||!(ty==5126&&!norm||norm&&matches!(ty,5121|5123)){
        return Err(accessor_error("Invalid COLOR accessor"));
    }
    let a=read_float_components(doc,bin,idx,c,true)?;
    if a.iter().any(|v|!(0.0..=1.0).contains(v)){return Err(accessor_error("COLOR component outside 0..1"));}
    Ok(a.chunks_exact(c).map(|v|[v[0],v[1],v[2],*v.get(3).unwrap_or(&1.)]).collect())
}
/// Blender 5.2 importer projects glTF linear color to BYTE_COLOR and reads back
/// scene-linear values. Native Mesh retains authored linear floats; this operation
/// is explicit (RGB sRGB byte rounding, alpha linear byte rounding).
pub fn blender_byte_color(linear:[f32;4])->[f32;4]{
    let mut result=linear;
    for v in &mut result[..3]{
        let x=v.clamp(0.,1.);let s=if x<=0.0031308{12.92*x}else{1.055*x.powf(1./2.4)-0.055};
        let q=(s*255.).round()/255.;
        *v=if q<=0.04045{q/12.92}else{((q+0.055)/1.055).powf(2.4)};
    }
    result[3]=(linear[3].clamp(0.,1.)*255.).round()/255.;
    result
}

fn read_f32_scalars(doc:&Value,bin:&[u8],acc_idx:usize,comps:usize)->Result<Vec<f32>,AetherError>{
    read_float_components(doc,bin,acc_idx,comps,false)
}
fn read_u16_vec4(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[u16; 4]>, AetherError> {
    let a=doc.get("accessors").and_then(|v|v.get(acc_idx)).ok_or_else(||accessor_error("Missing JOINTS accessor"))?;
    if a.get("type").and_then(Value::as_str)!=Some("VEC4")||a.get("normalized").and_then(Value::as_bool)==Some(true){return Err(accessor_error("Invalid JOINTS accessor"));}
    let (sl, count, stride, ty) = read_accessor_bytes(doc, bin, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        let q = match ty {
            5121 => {
                if o + 4 > sl.len() { return Err(AetherError::ParseError("u8 VEC4 truncated".into())); }
                [sl[o] as u16, sl[o + 1] as u16, sl[o + 2] as u16, sl[o + 3] as u16]
            }
            5123 => {
                if o + 8 > sl.len() { return Err(AetherError::ParseError("u16 VEC4 truncated".into())); }
                [
                    u16::from_le_bytes(sl[o..o + 2].try_into().unwrap()),
                    u16::from_le_bytes(sl[o + 2..o + 4].try_into().unwrap()),
                    u16::from_le_bytes(sl[o + 4..o + 6].try_into().unwrap()),
                    u16::from_le_bytes(sl[o + 6..o + 8].try_into().unwrap()),
                ]
            }
            _ => return Err(AetherError::ParseError(format!("Unsupported JOINTS_0 type {ty}"))),
        };
        out.push(q);
    }
    Ok(out)
}

fn read_f32_vec4(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 4]>, AetherError> {
    let flat = read_float_components(doc, bin, acc_idx,4,true)?;
    Ok(flat.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect())
}

fn read_mat4_vec(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<Mat4>, AetherError> {
    let flat = read_f32_scalars(doc, bin, acc_idx, 16)?;
    Ok(flat
        .chunks_exact(16)
        .map(|a| Mat4 {
            m: [
                [a[0] as f64, a[4] as f64, a[8] as f64, a[12] as f64],
                [a[1] as f64, a[5] as f64, a[9] as f64, a[13] as f64],
                [a[2] as f64, a[6] as f64, a[10] as f64, a[14] as f64],
                [a[3] as f64, a[7] as f64, a[11] as f64, a[15] as f64],
            ],
        })
        .collect())
}

fn read_indices(doc: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<u32>, AetherError> {
    let a=doc.get("accessors").and_then(|v|v.get(acc_idx)).ok_or_else(||accessor_error("Missing index accessor"))?;
    if a.get("type").and_then(Value::as_str)!=Some("SCALAR")||a.get("normalized").and_then(Value::as_bool)==Some(true){return Err(accessor_error("Invalid index accessor"));}
    let (sl, count, stride, ty) = read_accessor_bytes(doc, bin, acc_idx)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        let v = match ty {
            5121 => *sl.get(o).ok_or_else(|| AetherError::ParseError("u8 index truncated".into()))? as u32,
            5123 => {
                if o + 2 > sl.len() { return Err(AetherError::ParseError("u16 index truncated".into())); }
                u16::from_le_bytes(sl[o..o + 2].try_into().unwrap()) as u32
            }
            5125 => {
                if o + 4 > sl.len() { return Err(AetherError::ParseError("u32 index truncated".into())); }
                u32::from_le_bytes(sl[o..o + 4].try_into().unwrap())
            }
            _ => return Err(AetherError::ParseError(format!("Unsupported index type {ty}"))),
        };
        out.push(v);
    }
    Ok(out)
}

fn node_local_matrix(node: &Value) -> Mat4 {
    if let Some(arr) = node.get("matrix").and_then(|v| v.as_array()).filter(|a| a.len() == 16) {
        let f = |i: usize| arr[i].as_f64().unwrap_or(0.0);
        return Mat4 {
            m: [
                [f(0), f(4), f(8), f(12)],
                [f(1), f(5), f(9), f(13)],
                [f(2), f(6), f(10), f(14)],
                [f(3), f(7), f(11), f(15)],
            ],
        };
    }
    let t = node.get("translation").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
        .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)])
        .unwrap_or([0.0; 3]);
    let q = node.get("rotation").and_then(|v| v.as_array()).filter(|a| a.len() == 4)
        .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0), a[3].as_f64().unwrap_or(1.0)])
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = node.get("scale").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
        .map(|a| [a[0].as_f64().unwrap_or(1.0), a[1].as_f64().unwrap_or(1.0), a[2].as_f64().unwrap_or(1.0)])
        .unwrap_or([1.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r01 = 2.0 * (x * y - z * w);
    let r02 = 2.0 * (x * z + y * w);
    let r10 = 2.0 * (x * y + z * w);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let r12 = 2.0 * (y * z - x * w);
    let r20 = 2.0 * (x * z - y * w);
    let r21 = 2.0 * (y * z + x * w);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    Mat4 {
        m: [
            [r00 * s[0], r01 * s[1], r02 * s[2], t[0]],
            [r10 * s[0], r11 * s[1], r12 * s[2], t[1]],
            [r20 * s[0], r21 * s[1], r22 * s[2], t[2]],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

/// Import a complete glTF 2.0 binary (`.glb`) scene including multi-node transforms,
/// multi-primitive meshes, UVs (`TEXCOORD_0`), normals, and PBR materials.
pub fn import_glb_scene(bytes: &[u8]) -> Result<GlbScene, AetherError> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(AetherError::ParseError("Invalid GLB magic header".into()));
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(AetherError::ParseError(format!("Unsupported GLB version {version}")));
    }
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if total_len > bytes.len() {
        return Err(AetherError::ParseError("GLB declared length exceeds buffer".into()));
    }
    let mut off = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: &[u8] = &[];
    while off + 8 <= total_len {
        let clen = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        let ctype = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
        let end = off.checked_add(8).and_then(|s| s.checked_add(clen))
            .ok_or_else(|| AetherError::ParseError("GLB chunk overflow".into()))?;
        if end > total_len {
            return Err(AetherError::ParseError("GLB chunk exceeds declared length".into()));
        }
        if ctype == 0x4E4F534A { json_slice = Some(&bytes[off + 8..end]); }
        else if ctype == 0x004E4942 { bin_slice = &bytes[off + 8..end]; }
        off = end;
    }
    let doc: Value = serde_json::from_slice(json_slice.ok_or_else(|| AetherError::ParseError("GLB missing JSON chunk".into()))?)
        .map_err(|e| AetherError::ParseError(format!("GLB JSON parse error: {e}")))?;

    let extensions_used: Vec<String> = doc
        .get("extensionsUsed")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let mut extensions_required = Vec::new();
    if let Some(required) = doc.get("extensionsRequired") {
        let names = required.as_array().ok_or_else(|| accessor_error("Expected extensionsRequired array"))?;
        for name in names {
            let s = name.as_str().ok_or_else(|| accessor_error("Expected string in extensionsRequired"))?;
            let supported = matches!(
                s,
                "KHR_mesh_quantization"
                    | "KHR_lights_punctual"
                    | "KHR_texture_transform"
                    | "KHR_materials_emissive_strength"
                    | "KHR_materials_clearcoat"
                    | "KHR_materials_transmission"
                    | "KHR_materials_ior"
            );
            if !supported {
                return Err(accessor_error("Unsupported required GLB extension"));
            }
            if !extensions_used.iter().any(|u| u == s) {
                return Err(accessor_error("Required extension missing from extensionsUsed"));
            }
            extensions_required.push(s.to_string());
        }
    }

    let mut images = Vec::new();
    if let Some(imgs) = doc.get("images").and_then(|v| v.as_array()) {
        for (i, im) in imgs.iter().enumerate() {
            let Some(bv_idx) = im.get("bufferView").and_then(|v| v.as_u64()).map(|u| u as usize) else { continue };
            let Some(bv) = doc.get("bufferViews").and_then(|v| v.get(bv_idx)) else { continue };
            let bo = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let bl = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(end) = bo.checked_add(bl) {
                if end <= bin_slice.len() {
                    images.push(GlbImage {
                        name: im.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| format!("Image_{i}")),
                        mime_type: im.get("mimeType").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        bytes: bin_slice[bo..end].to_vec(),
                    });
                }
            }
        }
    }
    let textures = doc.get("textures").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let mut materials = Vec::new();
    if let Some(mats) = doc.get("materials").and_then(|v| v.as_array()) {
        for (i, m) in mats.iter().enumerate() {
            let pbr = m.get("pbrMetallicRoughness");
            let base_color = pbr.and_then(|p| p.get("baseColorFactor")).and_then(|v| v.as_array())
                .filter(|a| a.len() == 4)
                .map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32, a[2].as_f64().unwrap_or(1.0) as f32, a[3].as_f64().unwrap_or(1.0) as f32])
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let base_color_tex = pbr.and_then(|p| p.get("baseColorTexture"));
            let base_color_image_index = base_color_tex
                .and_then(|t| t.get("index"))
                .and_then(|v| v.as_u64())
                .and_then(|ti| textures.get(ti as usize))
                .and_then(|tex| tex.get("source"))
                .and_then(|v| v.as_u64())
                .map(|si| si as usize);
            let base_color_tex_transform = base_color_tex
                .and_then(|t| t.get("extensions"))
                .and_then(|e| e.get("KHR_texture_transform"))
                .map(|tt| {
                    let off = tt.get("offset").and_then(Value::as_array).filter(|a| a.len() == 2)
                        .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32])
                        .unwrap_or([0.0, 0.0]);
                    let scl = tt.get("scale").and_then(Value::as_array).filter(|a| a.len() == 2)
                        .map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32])
                        .unwrap_or([1.0, 1.0]);
                    GlbTextureTransform {
                        offset: off,
                        rotation: tt.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                        scale: scl,
                        tex_coord: tt.get("texCoord").and_then(Value::as_u64).map(|u| u as usize),
                    }
                });
            let emissive_factor = m.get("emissiveFactor").and_then(Value::as_array).filter(|a| a.len() == 3)
                .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32])
                .unwrap_or([0.0, 0.0, 0.0]);
            let mext = m.get("extensions");
            let emissive_strength = mext.and_then(|e| e.get("KHR_materials_emissive_strength"))
                .and_then(|x| x.get("emissiveStrength")).and_then(Value::as_f64).unwrap_or(1.0) as f32;
            let clearcoat = mext.and_then(|e| e.get("KHR_materials_clearcoat"));
            let clearcoat_factor = clearcoat.and_then(|x| x.get("clearcoatFactor")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let clearcoat_roughness_factor = clearcoat.and_then(|x| x.get("clearcoatRoughnessFactor")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let transmission_factor = mext.and_then(|e| e.get("KHR_materials_transmission"))
                .and_then(|x| x.get("transmissionFactor")).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let ior = mext.and_then(|e| e.get("KHR_materials_ior"))
                .and_then(|x| x.get("ior")).and_then(Value::as_f64).unwrap_or(1.5) as f32;
            materials.push(GlbMaterial {
                name: m.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| format!("Mat_{i}")),
                base_color,
                metallic: pbr.and_then(|p| p.get("metallicFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                roughness: pbr.and_then(|p| p.get("roughnessFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                base_color_image_index,
                emissive_factor,
                emissive_strength,
                clearcoat_factor,
                clearcoat_roughness_factor,
                transmission_factor,
                ior,
                base_color_tex_transform,
            });
        }
    }

    let nodes = doc.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut is_child = vec![false; nodes.len()];
    let mut parent_of = vec![None::<usize>; nodes.len()];
    for (pi, n) in nodes.iter().enumerate() {
        if let Some(ch) = n.get("children").and_then(|v| v.as_array()) {
            for c in ch {
                if let Some(ci) = c.as_u64() {
                    if (ci as usize) < is_child.len() {
                        is_child[ci as usize] = true;
                        parent_of[ci as usize] = Some(pi);
                    }
                }
            }
        }
    }

    let mut skins = Vec::new();
    if let Some(sj_list) = doc.get("skins").and_then(|v| v.as_array()) {
        for (si, sj) in sj_list.iter().enumerate() {
            let joint_ids: Vec<usize> = sj.get("joints").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).collect())
                .unwrap_or_default();
            let mut node_to_local = std::collections::HashMap::new();
            for (li, &ni) in joint_ids.iter().enumerate() {
                node_to_local.insert(ni, li);
            }
            let joint_names: Vec<String> = joint_ids.iter().map(|&ni| {
                nodes.get(ni).and_then(|n| n.get("name")).and_then(|v| v.as_str()).map(String::from)
                    .unwrap_or_else(|| format!("Joint_{ni}"))
            }).collect();
            let joint_parents: Vec<Option<usize>> = joint_ids.iter()
                .map(|&ni| parent_of.get(ni).copied().flatten().and_then(|p| node_to_local.get(&p).copied()))
                .collect();
            let joint_local_matrices: Vec<Mat4> = joint_ids.iter()
                .map(|&ni| nodes.get(ni).map(node_local_matrix).unwrap_or(Mat4::IDENTITY))
                .collect();
            let inverse_bind_matrices = match sj.get("inverseBindMatrices").and_then(|v| v.as_u64()) {
                Some(ai) => read_mat4_vec(&doc, bin_slice, ai as usize)?,
                None => vec![Mat4::IDENTITY; joint_ids.len()],
            };
            skins.push(GlbSkin {
                name: sj.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| format!("Skin_{si}")),
                joint_names,
                joint_parents,
                joint_local_matrices,
                inverse_bind_matrices,
            });
        }
    }

    let mut animations = Vec::new();
    if let Some(anims) = doc.get("animations").and_then(|v| v.as_array()) {
        for (ai, aj) in anims.iter().enumerate() {
            let samplers = aj.get("samplers").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let mut channels = Vec::new();
            if let Some(ch_list) = aj.get("channels").and_then(|v| v.as_array()) {
                for ch in ch_list {
                    let Some(s_idx) = ch.get("sampler").and_then(|v| v.as_u64()).map(|u| u as usize) else { continue };
                    let Some(samp) = samplers.get(s_idx) else { continue };
                    let Some(target) = ch.get("target") else { continue };
                    let Some(node_idx) = target.get("node").and_then(|v| v.as_u64()).map(|u| u as usize) else { continue };
                    let path = target.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let comps = match path.as_str() {
                        "translation" | "scale" => 3,
                        "rotation" => 4,
                        _ => continue,
                    };
                    let Some(in_acc) = samp.get("input").and_then(|v| v.as_u64()).map(|u| u as usize) else { continue };
                    let Some(out_acc) = samp.get("output").and_then(|v| v.as_u64()).map(|u| u as usize) else { continue };
                    let times = read_f32_scalars(&doc, bin_slice, in_acc, 1)?;
                    let values = read_f32_scalars(&doc, bin_slice, out_acc, comps)?;
                    let interp = samp.get("interpolation").and_then(|v| v.as_str()).unwrap_or("LINEAR").to_string();
                    let node_name = nodes.get(node_idx).and_then(|n| n.get("name")).and_then(|v| v.as_str())
                        .map(String::from).unwrap_or_else(|| format!("Node_{node_idx}"));
                    channels.push(GlbAnimChannel { node_index: node_idx, node_name, path, interpolation: interp, times, values });
                }
            }
            animations.push(GlbAnimation {
                name: aj.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| format!("Anim_{ai}")),
                channels,
            });
        }
    }

    let light_defs = doc
        .get("extensions")
        .and_then(|e| e.get("KHR_lights_punctual"))
        .and_then(|l| l.get("lights"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut lights = Vec::new();
    let mut objects = Vec::new();
    let mut stack: Vec<(usize, Mat4)> = (0..nodes.len()).filter(|&i| !is_child[i]).map(|i| (i, Mat4::IDENTITY)).collect();
    let mut visited = vec![false; nodes.len()];
    while let Some((ni, parent_m)) = stack.pop() {
        if visited[ni] { continue; }
        visited[ni] = true;
        let node = &nodes[ni];
        let world_m = parent_m.mul_mat(node_local_matrix(node));
        if let Some(li) = node
            .get("extensions")
            .and_then(|e| e.get("KHR_lights_punctual"))
            .and_then(|x| x.get("light"))
            .and_then(Value::as_u64)
            .map(|u| u as usize)
        {
            if let Some(ld) = light_defs.get(li) {
                let kind = ld.get("type").and_then(Value::as_str).unwrap_or("point").to_string();
                let color = ld.get("color").and_then(Value::as_array).filter(|a| a.len() == 3)
                    .map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32, a[2].as_f64().unwrap_or(1.0) as f32])
                    .unwrap_or([1.0, 1.0, 1.0]);
                let spot = ld.get("spot");
                lights.push(GlbPunctualLight {
                    name: ld.get("name").or_else(|| node.get("name")).and_then(Value::as_str)
                        .map(String::from).unwrap_or_else(|| format!("Light_{li}")),
                    kind,
                    color,
                    intensity: ld.get("intensity").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                    range: ld.get("range").and_then(Value::as_f64).map(|x| x as f32),
                    inner_cone_angle: spot.and_then(|s| s.get("innerConeAngle")).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    outer_cone_angle: spot.and_then(|s| s.get("outerConeAngle")).and_then(Value::as_f64).unwrap_or(std::f64::consts::FRAC_PI_4) as f32,
                    world_matrix: world_m,
                });
            }
        }
        if let Some(mi) = node.get("mesh").and_then(|v| v.as_u64()) {
            if let Some(mesh_j) = doc.get("meshes").and_then(|v| v.get(mi as usize)) {
                let obj_name = node.get("name").or_else(|| mesh_j.get("name")).and_then(|v| v.as_str()).unwrap_or("GlbObject").to_string();
                let mut all_v: Vec<[f64; 3]> = Vec::new();
                let mut all_f: Vec<Face> = Vec::new();
                let mut all_uv: std::collections::BTreeMap<usize,Vec<Vec<[f32;2]>>>=std::collections::BTreeMap::new();
                let mut all_joints: Vec<[u16; 4]> = Vec::new();
                let mut all_weights: Vec<[f32; 4]> = Vec::new();
                let mut all_normals:Vec<Option<[f64;3]>>=vec![];
                let mut all_tangents:Vec<Option<[f32;4]>>=vec![];
                let mut all_colors=std::collections::BTreeMap::<usize,Vec<[f32;4]>>::new();
                let target_names: Vec<String> = mesh_j.get("extras").and_then(|e| e.get("targetNames")).and_then(|v| v.as_array())
                    .map(|arr| arr.iter().enumerate().map(|(ti, x)| x.as_str().map(String::from).unwrap_or_else(|| format!("Key_{ti}"))).collect())
                    .unwrap_or_default();
                let target_weights: Vec<f32> = mesh_j.get("weights").and_then(|v| v.as_array())
                    .map(|arr| arr.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
                    .unwrap_or_default();
                let mut morph_offsets: Vec<Vec<[f64; 3]>> = Vec::new();
                let mut mat_indices: Vec<usize> = Vec::new();
                let mut mat_slots: Vec<String> = Vec::new();
                let skin_index = node.get("skin").and_then(|v| v.as_u64()).map(|u| u as usize);
                if let Some(prims) = mesh_j.get("primitives").and_then(|v| v.as_array()) {
                    for prim in prims {
                        let Some(pos_idx) = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(|v| v.as_u64()) else { continue };
                        let vs = read_f32_vec3(&doc, bin_slice, pos_idx as usize)?;
                        let base_v = u32::try_from(all_v.len()).map_err(|_|accessor_error("Mesh vertex count overflow"))?;
                        if (base_v as usize).checked_add(vs.len()).ok_or_else(||accessor_error("Mesh vertex count overflow"))?>u32::MAX as usize{return Err(accessor_error("Mesh vertex count overflow"));}
                        let attrs=prim.get("attributes").and_then(Value::as_object).ok_or_else(||accessor_error("Missing mesh attributes"))?;
                        let idx=|name:&str|->Result<Option<usize>,AetherError>{attrs.get(name).map(|v|v.as_u64().and_then(|i|usize::try_from(i).ok()).ok_or_else(||accessor_error("Bad mesh accessor index"))).transpose()};
                        let has_normals=idx("NORMAL")?.is_some();
                        if let Some(n)=idx("NORMAL")?{
                            let a=normal_or_tangent(&doc,bin_slice,n,3)?;
                            if a.len()!=3*vs.len(){return Err(accessor_error("Normal vertex count mismatch"));}
                            all_normals.extend(a.chunks_exact(3).map(|v|Some([v[0] as f64,v[1] as f64,v[2] as f64])));
                        }else{all_normals.resize(all_normals.len()+vs.len(),None);}
                        if let Some(n)=idx("TANGENT")?{
                            let a=normal_or_tangent(&doc,bin_slice,n,4)?;
                            if a.len()!=4*vs.len(){return Err(accessor_error("Tangent vertex count mismatch"));}
                            all_tangents.extend(a.chunks_exact(4).map(|v|Some([v[0],v[1],v[2],v[3]])));
                        }else{all_tangents.resize(all_tangents.len()+vs.len(),None);}
                        let mut colors=std::collections::BTreeMap::new();
                        for (name,i) in attrs{
                            if let Some(k)=name.strip_prefix("COLOR_"){
                                let k:usize=k.parse().map_err(|_|accessor_error("Bad COLOR semantic"))?;
                                if k>63{return Err(accessor_error("Too many COLOR layers"));}
                                let a=read_vertex_colors(&doc,bin_slice,i.as_u64().ok_or_else(||accessor_error("Bad COLOR accessor"))? as usize)?;
                                if a.len()!=vs.len(){return Err(accessor_error("Color vertex count mismatch"));}
                                if colors.insert(k,a).is_some(){return Err(accessor_error("Duplicate COLOR layer"));}
                                all_colors.entry(k).or_insert_with(||vec![[1.;4];base_v as usize]);
                            }
                        }
                        for (k,c) in &mut all_colors{
                            if let Some(v)=colors.remove(k){c.extend(v);}else{c.resize(c.len()+vs.len(),[1.;4]);}
                        }
                        let mut uvs=std::collections::BTreeMap::new();
                        for (name,idx) in prim.get("attributes").and_then(Value::as_object).into_iter().flatten(){
                            let Some(k)=name.strip_prefix("TEXCOORD_") else{continue};
                            let k:usize=k.parse().map_err(|_|accessor_error("Bad texture coordinate semantic"))?;
                            if k>63{return Err(accessor_error("Too many texture coordinate layers"));}
                            let a=read_f32_vec2(&doc,bin_slice,idx.as_u64().ok_or_else(||accessor_error("Bad UV accessor"))? as usize)?;
                            if a.len()!=vs.len(){return Err(accessor_error("UV vertex count mismatch"));}
                            if uvs.insert(k,a).is_some(){return Err(accessor_error("Duplicate UV layer"));}
                            all_uv.entry(k).or_insert_with(||vec![vec![[0.;2];3];all_f.len()]);
                        }
                        if let Some(j_idx) = prim.get("attributes").and_then(|a| a.get("JOINTS_0")).and_then(|v| v.as_u64()) {
                            let js = read_u16_vec4(&doc, bin_slice, j_idx as usize)?;
                            if js.len()!=vs.len(){return Err(accessor_error("JOINTS count mismatch"));}
                            all_joints.extend(js);
                        }
                        if let Some(w_idx) = prim.get("attributes").and_then(|a| a.get("WEIGHTS_0")).and_then(|v| v.as_u64()) {
                            let ws = read_f32_vec4(&doc, bin_slice, w_idx as usize)?;
                            if ws.len()!=vs.len(){return Err(accessor_error("WEIGHTS count mismatch"));}
                            all_weights.extend(ws);
                        }
                        if let Some(tgs) = prim.get("targets").and_then(|v| v.as_array()) {
                            if morph_offsets.len() < tgs.len() {
                                morph_offsets.resize_with(tgs.len(), || vec![[0.0; 3]; base_v as usize]);
                            }
                            for (ti, tg) in tgs.iter().enumerate() {
                                if let Some(tp) = tg.get("POSITION").and_then(|v| v.as_u64()) {
                                    let ds = geom_vec3(&doc, bin_slice, tp as usize,true)?;
                                    if ds.len()!=vs.len(){return Err(accessor_error("Morph count mismatch"));}
                                    morph_offsets[ti].extend(ds);
                                } else {
                                    morph_offsets[ti].extend(std::iter::repeat_n([0.0; 3], vs.len()));
                                }
                            }
                            for t in morph_offsets.iter_mut().skip(tgs.len()){t.extend(std::iter::repeat_n([0.0;3],vs.len()));}
                        } else {
                            for mo in &mut morph_offsets {
                                mo.extend(std::iter::repeat_n([0.0; 3], vs.len()));
                            }
                        }
                        let indices = match prim.get("indices").and_then(|v| v.as_u64()) {
                            Some(ii) => read_indices(&doc, bin_slice, ii as usize)?,
                            None => (0..vs.len() as u32).collect(),
                        };
                        let slot_idx = if let Some(mid) = prim.get("material").and_then(|v| v.as_u64()) {
                            let mid = mid as usize;
                            if let Some(p) = mat_indices.iter().position(|&x| x == mid) {
                                p as u32
                            } else {
                                mat_indices.push(mid);
                                mat_slots.push(materials.get(mid).map(|m| m.name.clone()).unwrap_or_else(|| format!("Mat_{mid}")));
                                (mat_indices.len() - 1) as u32
                            }
                        } else { 0 };
                        if prim.get("mode").and_then(Value::as_u64).unwrap_or(4)!=4{return Err(accessor_error("Non-triangle glTF topology not supported here"));}
                        if indices.len()%3!=0||indices.iter().any(|&i|i as usize>=vs.len()){return Err(accessor_error("Invalid triangle indices"));}
                        all_v.extend(vs);
                        for tri in indices.chunks_exact(3) {
                            all_f.push(Face {
                                vertices: vec![base_v + tri[0], base_v + tri[1], base_v + tri[2]],
                                material_index: slot_idx,
                                smooth: has_normals,
                            });
                            for (i,layer) in &mut all_uv{
                                layer.push(if let Some(p)=uvs.get(i){tri.iter().map(|&j|p[j as usize]).collect()}else{vec![[0.;2];3]});
                            }
                        }
                    }
                }
                if !all_v.is_empty() && !all_f.is_empty() {
                    let mut mesh = Mesh::new(&obj_name, all_v, all_f);
                    mesh.material_slots = mat_slots;
                    if all_normals.iter().any(Option::is_some){
                        for (p,n) in mesh.vertex_normals.iter_mut().zip(all_normals.iter()){if let Some(n)=n{*p=*n;}}
                        mesh.custom_attributes.push(CustomAttribute{name:"gltf_normal".into(),domain:"POINT".into(),
                            values:AttributeValues::Vec3(mesh.vertex_normals.iter().map(|p|p.map(|x|x as f32)).collect())});
                        mesh.custom_attributes.push(CustomAttribute{name:"gltf_normal_valid".into(),domain:"POINT".into(),
                            values:AttributeValues::Bool(all_normals.iter().map(Option::is_some).collect())});
                    }
                    if all_tangents.iter().any(Option::is_some){
                        mesh.custom_attributes.push(CustomAttribute{name:"gltf_tangent".into(),domain:"POINT".into(),
                            values:AttributeValues::Vec3(all_tangents.iter().map(|x|x.map_or([0.;3],|v|[v[0],v[1],v[2]])).collect())});
                        mesh.custom_attributes.push(CustomAttribute{name:"gltf_tangent_sign".into(),domain:"POINT".into(),
                            values:AttributeValues::Float(all_tangents.iter().map(|x|x.map_or(0.,|v|v[3])).collect())});
                        mesh.custom_attributes.push(CustomAttribute{name:"gltf_tangent_valid".into(),domain:"POINT".into(),
                            values:AttributeValues::Bool(all_tangents.iter().map(Option::is_some).collect())});
                    }
                    for (k,v) in all_colors{
                        mesh.vertex_colors.insert(if k==0{"Color".into()}else{format!("Color.{k:03}")},v);
                    }
                    for (i,face_corner_uvs) in all_uv {
                        mesh.uv_layers.push(UvLayer{name:if i==0{"UVMap".into()}else{format!("UVMap.{i:03}")},face_corner_uvs});
                    }
                    if !morph_offsets.is_empty() {
                        mesh.shape_keys.push(ShapeKey { name: "Basis".into(), value: 1.0, offsets: vec![[0.0; 3]; mesh.vertices.len()] });
                        for (ti, offs) in morph_offsets.into_iter().enumerate() {
                            if offs.len() == mesh.vertices.len() {
                                let nm = target_names.get(ti).cloned().unwrap_or_else(|| format!("Key_{ti}"));
                                let val = target_weights.get(ti).copied().unwrap_or(0.0);
                                mesh.shape_keys.push(ShapeKey { name: nm, value: val, offsets: offs });
                            }
                        }
                    }
                    objects.push(GlbSceneObject {
                        name: obj_name,
                        mesh,
                        world_matrix: world_m,
                        material_indices: mat_indices,
                        skin_index,
                        joint_indices: all_joints,
                        joint_weights: all_weights,
                    });
                }
            }
        }
        if let Some(ch) = node.get("children").and_then(|v| v.as_array()) {
            for c in ch {
                if let Some(ci) = c.as_u64() {
                    if (ci as usize) < nodes.len() { stack.push((ci as usize, world_m)); }
                }
            }
        }
    }
    Ok(GlbScene { objects, materials, images, skins, animations, lights, extensions_used, extensions_required })
}

#[cfg(test)]
mod codex_w2_quant_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn signed_geometry_quantization_is_explicit() {
        let q = json!({
            "extensionsRequired":["KHR_mesh_quantization"],
            "bufferViews":[{"buffer":0,"byteLength":8,"byteStride":8}],
            "accessors":[{"bufferView":0,"count":1,"componentType":5122,"type":"VEC3"}]
        });
        let bin=[255,255,1,128,255,127,99,88];
        assert_eq!(geom_vec3(&q,&bin,0,false).unwrap(),vec![[-1.,-32767.,32767.]]);
        let mut no=q.clone();
        no.as_object_mut().unwrap().remove("extensionsRequired");
        assert!(geom_vec3(&no,&bin,0,false).is_err());
    }
    #[test]
    fn signed_normalization_and_tangent_handedness() {
        let mut q=json!({
            "extensionsRequired":["KHR_mesh_quantization"],
            "bufferViews":[{"buffer":0,"byteLength":4}],
            "accessors":[{"bufferView":0,"count":1,"componentType":5120,"type":"VEC4","normalized":true}]
        });
        assert_eq!(normal_or_tangent(&q,&[128,0,0,127],0,4).unwrap(),vec![-1.,0.,0.,1.]);
        assert!(normal_or_tangent(&q,&[0,0,0,127],0,4).is_err());
        assert!(normal_or_tangent(&q,&[127,0,0,64],0,4).is_err());
        q["accessors"][0]["normalized"]=json!(false);
        assert!(normal_or_tangent(&q,&[127,0,0,127],0,4).is_err());
    }
    #[test]
    fn byte_color_projection_explicitly_quantizes_alpha_and_rgb_differently() {
        let c=blender_byte_color([0.,0.5,1.,0.5]);
        assert_eq!(c[0],0.);assert_eq!(c[2],1.);assert_eq!(c[3],128./255.);
        assert!((c[1]-0.50288646).abs()<2e-7);
    }
}

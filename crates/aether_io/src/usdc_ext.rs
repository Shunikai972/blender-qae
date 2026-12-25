//! Pure-Rust Pixar USD Crate (`.usdc` 0.8.0) **UsdShade & UsdSkel** extractor.
//! Reads `UsdPreviewSurface` PBR shader inputs (`diffuseColor`, `metallic`, `roughness`,
//! `ior`, `opacity`), `UsdSkel::Skeleton` (`joints`, `bindTransforms`, `restTransforms`),
//! and bound mesh skinning primvars (`primvars:skel:jointIndices`, `primvars:skel:jointWeights`).

use crate::usdc::{
    decode_fields, decode_fieldsets, decode_paths, decode_specs, decode_tokens,
    parse_usdc_header, read_int_array, REP_ARRAY_BIT, REP_COMPRESSED_BIT, REP_INLINE_BIT,
    REP_PAYLOAD_MASK,
};
use aether_core::AetherError;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct UsdcMaterial {
    pub name: String,
    pub diffuse_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub opacity: f32,
}

#[derive(Debug, Clone)]
pub struct SkelMeshBinding {
    pub mesh_path:String,
    pub skeleton_path:String,
    pub joint_indices:Vec<i32>,
    pub joint_weights:Vec<f32>,
}
#[derive(Debug,Clone)]
pub struct UsdcSkeleton {
    pub path: String,
    pub joints: Vec<String>,
    pub bind_transforms: Vec<[f64; 16]>,
    pub rest_transforms: Vec<[f64; 16]>,
    pub joint_indices: Vec<i32>,
    pub joint_weights: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct UsdcShadeSkel {
    pub materials: Vec<UsdcMaterial>,
    pub skeletons: Vec<UsdcSkeleton>,
    /// Multiple meshes are kept separate; no implicit assignment to every skeleton.
    pub mesh_bindings:Vec<SkelMeshBinding>,
}

fn read_f32_scalar(data: &[u8], rep: u64) -> Option<f32> {
    if (rep & REP_ARRAY_BIT) != 0 {
        return None;
    }
    if (rep & REP_INLINE_BIT) != 0 {
        return Some(f32::from_bits((rep & 0xFFFF_FFFF) as u32));
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    let bytes = data.get(off..off + 4)?;
    Some(f32::from_le_bytes(bytes.try_into().ok()?))
}

fn read_vec3f_scalar(data: &[u8], rep: u64) -> Option<[f32; 3]> {
    if (rep & REP_ARRAY_BIT) != 0 || (rep & REP_INLINE_BIT) != 0 {
        return None;
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    let b = data.get(off..off + 12)?;
    Some([
        f32::from_le_bytes(b[0..4].try_into().ok()?),
        f32::from_le_bytes(b[4..8].try_into().ok()?),
        f32::from_le_bytes(b[8..12].try_into().ok()?),
    ])
}

pub(crate) fn read_f32_array(data: &[u8], rep: u64) -> Option<Vec<f32>> {
    if rep & REP_ARRAY_BIT==0 || rep & REP_INLINE_BIT!=0 {return None;}
    let off=(rep&REP_PAYLOAD_MASK) as usize;
    let n=usize::try_from(u64::from_le_bytes(data.get(off..off+8)?.try_into().ok()?)).ok()?;
    if n>16_000_000{return None;}
    if rep & REP_COMPRESSED_BIT!=0 {
        match *data.get(off+8)? {
            b'i'=>return Some(crate::usdc::decode_coded_ints(data,off+9,n).ok()?.0.into_iter().map(|v|v as f32).collect()),
            b't'=>{
                let m=u32::from_le_bytes(data.get(off+9..off+13)?.try_into().ok()?) as usize;
                if m==0 || m>n {return None;}
                let lut=data.get(off+13..off+13+m*4)?;
                let idx=crate::usdc::decode_coded_ints(data,off+13+m*4,n).ok()?.0;
                return idx.into_iter().map(|i|{let i=usize::try_from(i).ok()?.checked_mul(4)?;
                    Some(f32::from_le_bytes(lut.get(i..i+4)?.try_into().ok()?))}).collect();
            },_=>return None
        }
    }
    Some(data.get(off+8..off+8+n*4)?.chunks_exact(4).map(|p|f32::from_le_bytes(p.try_into().unwrap())).collect())
}

/// Single-layer relationship target list. Explicit empty relationships block inheritance.
fn relation_targets(data:&[u8],rep:u64,paths:&[String])->Option<Vec<String>>{
    if rep & (REP_ARRAY_BIT|REP_INLINE_BIT)!=0{return None;}
    let mut at=(rep&REP_PAYLOAD_MASK) as usize;
    let f=*data.get(at)?;at+=1;if f&128!=0{return None;}
    let mut out=vec![];
    for bit in [2,4,32,64,8,16]{if f&bit==0{continue;}
        let n=usize::try_from(u64::from_le_bytes(data.get(at..at+8)?.try_into().ok()?)).ok()?;at+=8;
        if n>1_000_000{return None;}
        for _ in 0..n{let idx=u32::from_le_bytes(data.get(at..at+4)?.try_into().ok()?) as usize;at+=4;
            let name=paths.get(idx)?;
            if bit==8{out.retain(|p|p!=name);}
            else if bit!=16 && !out.contains(name){out.push(name.clone());}
        }
    }
    Some(out)
}

pub(crate) fn read_token_array(data: &[u8], rep: u64, tokens: &[String]) -> Option<Vec<String>> {
    if (rep & REP_ARRAY_BIT) == 0 || (rep & REP_INLINE_BIT) != 0 || (rep & REP_COMPRESSED_BIT) != 0 {
        return None;
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    let n = u64::from_le_bytes(data.get(off..off + 8)?.try_into().ok()?) as usize;
    let end = off.checked_add(8)?.checked_add(n.checked_mul(4)?)?;
    if end > data.len() { return None; }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let tidx = u32::from_le_bytes(data[off + 8 + i * 4..off + 12 + i * 4].try_into().unwrap()) as usize;
        out.push(tokens.get(tidx).cloned().unwrap_or_default());
    }
    Some(out)
}

fn read_matrix4d_array(data: &[u8], rep: u64) -> Option<Vec<[f64; 16]>> {
    if (rep & REP_ARRAY_BIT) == 0 || (rep & REP_INLINE_BIT) != 0 || (rep & REP_COMPRESSED_BIT) != 0 {
        return None;
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    let n = u64::from_le_bytes(data.get(off..off + 8)?.try_into().ok()?) as usize;
    let end = off.checked_add(8)?.checked_add(n.checked_mul(128)?)?;
    if end > data.len() { return None; }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let base = off + 8 + i * 128;
        let mut m = [0.0f64; 16];
        for k in 0..16 {
            m[k] = f64::from_le_bytes(data[base + k * 8..base + k * 8 + 8].try_into().unwrap());
        }
        out.push(m);
    }
    Some(out)
}

/// Extract `UsdShade` (`UsdPreviewSurface` material parameters) and `UsdSkel`
/// (skeleton joint paths, bind/rest transforms, and bound mesh skin indices/weights).
pub fn import_usdc_shade_and_skel(data: &[u8]) -> Result<UsdcShadeSkel, AetherError> {
    let header = parse_usdc_header(data)?;
    let tokens = decode_tokens(data, &header)?;
    let fields = decode_fields(data, &header)?;
    let fieldsets = decode_fieldsets(data, &header)?;
    let paths = decode_paths(data, &header, &tokens)?;
    let specs = decode_specs(data, &header)?;

    let mut prim_types: BTreeMap<String, String> = BTreeMap::new();
    let mut defaults: BTreeMap<String, u64> = BTreeMap::new();

    let mut relations=BTreeMap::<String,Vec<String>>::new();
    for &(pid, fs_start, _spec_ty) in &specs {
        let Some(path) = paths.get(pid) else { continue };
        let mut cursor = fs_start;
        while cursor < fieldsets.len() && fieldsets[cursor] >= 0 {
            let fi = fieldsets[cursor] as usize;
            if let Some(&(tok_i, rep)) = fields.get(fi) {
                let fname = tokens.get(tok_i).map(|s| s.as_str()).unwrap_or("");
                if fname == "typeName" && !path.contains('.') && (rep & REP_INLINE_BIT) != 0 {
                    let t = (rep & 0xFFFF_FFFF) as usize;
                    if let Some(tn) = tokens.get(t) {
                        prim_types.insert(path.clone(), tn.clone());
                    }
                } else if fname=="targetPaths" && path.ends_with(".skel:skeleton") {
                    let owner=path.trim_end_matches(".skel:skeleton");
                    relations.insert(owner.to_owned(),relation_targets(data,rep,&paths).ok_or_else(||
                        AetherError::ParseError("Invalid USDC skeleton relationship".into()))?);
                } else if fname == "default" && path.contains('.') {
                    defaults.insert(path.clone(), rep);
                }
            }
            cursor += 1;
        }
    }

    let mut materials = Vec::new();
    for (path, ty) in &prim_types {
        if ty != "Shader" {
            continue;
        }
        let Some(&dc_rep) = defaults.get(&format!("{path}.inputs:diffuseColor")) else {
            continue;
        };
        let diffuse_color = read_vec3f_scalar(data, dc_rep).unwrap_or([0.8, 0.8, 0.8]);
        let metallic = defaults.get(&format!("{path}.inputs:metallic")).and_then(|&r| read_f32_scalar(data, r)).unwrap_or(0.0);
        let roughness = defaults.get(&format!("{path}.inputs:roughness")).and_then(|&r| read_f32_scalar(data, r)).unwrap_or(0.5);
        let ior = defaults.get(&format!("{path}.inputs:ior")).and_then(|&r| read_f32_scalar(data, r)).unwrap_or(1.5);
        let opacity = defaults.get(&format!("{path}.inputs:opacity")).and_then(|&r| read_f32_scalar(data, r)).unwrap_or(1.0);
        // Material name is parent prim name (e.g. /root/_materials/GoldMat/Principled_BSDF -> GoldMat).
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let name = if parts.len() >= 2 { parts[parts.len() - 2] } else { parts.last().copied().unwrap_or("Material") }.to_string();
        materials.push(UsdcMaterial { name, diffuse_color, metallic, roughness, ior, opacity });
    }

    let mut mesh_bindings=Vec::new();
    for (mesh,kind) in &prim_types {
        if kind!="Mesh"{continue;}
        let mut owner=mesh.as_str();let mut targets=None;
        while !owner.is_empty(){if let Some(r)=relations.get(owner){targets=Some(r);break;}
            owner=owner.rsplit_once('/').map_or("",|x|x.0);}
        let Some([skel])=targets.map(Vec::as_slice) else{continue};
        if prim_types.get(skel).map(String::as_str)!=Some("Skeleton"){continue;}
        let ji=defaults.get(&format!("{mesh}.primvars:skel:jointIndices"));
        let jw=defaults.get(&format!("{mesh}.primvars:skel:jointWeights"));
        if ji.is_none()&&jw.is_none(){continue;}
        let invalid=||AetherError::ParseError(format!("Invalid or unsupported USDC skin binding at {mesh}"));
        let (&ir,&wr)=ji.zip(jw).ok_or_else(invalid)?;
        if ir&REP_ARRAY_BIT==0 || ir&REP_INLINE_BIT!=0{return Err(invalid());}
        let off=(ir&REP_PAYLOAD_MASK) as usize;
        let n=u64::from_le_bytes(data.get(off..off+8).ok_or_else(invalid)?.try_into().unwrap());
        if n>16_000_000{return Err(invalid());}
        let ids=read_int_array(data,off,ir&REP_COMPRESSED_BIT!=0)?;
        let w=read_f32_array(data,wr).ok_or_else(invalid)?;
        if ids.len()!=w.len() || ids.iter().any(|&i|i<0) || w.iter().any(|&x|!x.is_finite()||x<0.){return Err(invalid());}
        mesh_bindings.push(SkelMeshBinding{mesh_path:mesh.clone(),skeleton_path:skel.clone(),joint_indices:ids,joint_weights:w});
    }

    let mut skeletons = Vec::new();
    for (path, ty) in &prim_types {
        if ty != "Skeleton" {
            continue;
        }
        let joints = defaults
            .get(&format!("{path}.joints"))
            .and_then(|&r| read_token_array(data, r, &tokens))
            .unwrap_or_default();
        let bind_transforms = defaults
            .get(&format!("{path}.bindTransforms"))
            .and_then(|&r| read_matrix4d_array(data, r))
            .unwrap_or_default();
        let rest_transforms = defaults
            .get(&format!("{path}.restTransforms"))
            .and_then(|&r| read_matrix4d_array(data, r))
            .unwrap_or_default();
        let mut matching=mesh_bindings.iter().filter(|b|&b.skeleton_path==path);
        let one=matching.next().filter(|_|matching.next().is_none());
        skeletons.push(UsdcSkeleton {
            path: path.clone(),
            joints,
            bind_transforms,
            rest_transforms,
            joint_indices: one.map_or_else(Vec::new,|m|m.joint_indices.clone()),
            joint_weights: one.map_or_else(Vec::new,|m|m.joint_weights.clone()),
        });
    }

    Ok(UsdcShadeSkel { materials, skeletons, mesh_bindings })
}

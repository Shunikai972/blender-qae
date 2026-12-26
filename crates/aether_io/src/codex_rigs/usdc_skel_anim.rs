//! Native USD SkelAnimation numeric arrays. Quaternion storage in a crate is xyzw;
//! the public API is wxyz. Source: OpenUSD Sdf/crateDataTypes.h and Gf/quatf.h.
#![forbid(unsafe_code)]
use super::{rd_u64,read_double_array};
use crate::usdc::{decode_tokens,decode_specs,decode_fields,decode_fieldsets,decode_paths,parse_usdc_header,REP_ARRAY_BIT,REP_PAYLOAD_MASK,REP_COMPRESSED_BIT,REP_INLINE_BIT};
use aether_core::AetherError;
use std::collections::{BTreeMap,BTreeSet};
fn bad(s:&str)->AetherError{AetherError::ParseError(s.into())}
#[derive(Default)]
pub struct Samples<const N:usize>{precision:Option<u8>,pub default:Option<Vec<[f64;N]>>,pub keys:Vec<(f64,Vec<[f64;N]>)>}
pub struct Clip{pub path:String,pub joints:Vec<String>,pub blends:Vec<String>,pub translations:Samples<3>,pub rotations:Samples<4>,pub scales:Samples<3>,pub weights:Samples<1>}
impl<const N:usize> Samples<N>{
    fn set_precision(&mut self,rep:u64)->Result<(),AetherError>{
        let prec=match ((rep>>48)&255) as u8{18|25=>16,8|17|24=>32,16|23=>64,_=>return Err(bad("Unexpected numerical joint storage"))};
        if self.precision.is_some_and(|p|p!=prec){return Err(bad("USD joint sample type changed"));}
        self.precision=Some(prec);Ok(())
    }
    fn round(&self,x:f64)->f64{
        match self.precision{
            Some(16)=>{ // GfVec*h arithmetic is stored as pxr::half after every vector operation.
                let y=f64::from(x as f32);let a=y.abs();if a>=65520. {return f64::INFINITY.copysign(y);}
                let exponent=((a.to_bits()>>52)&2047) as i32-1023;
                let unit=2.0_f64.powi((exponent-10).max(-24));((a/unit).round_ties_even()*unit).copysign(y)
            }
            Some(32)=>f64::from(x as f32),_=>x
        }
    }
    fn sample_with(&self,t:f64,interp:impl Fn([f64;N],[f64;N],f64)->[f64;N])->Result<Vec<[f64;N]>,AetherError>{
        if !t.is_finite(){return Err(bad("Invalid USD time"));}
        if self.keys.is_empty(){return Ok(self.default.clone().unwrap_or_default());}
        let j=self.keys.partition_point(|(u,_)|*u<=t);
        if j==0{return Ok(self.keys[0].1.clone());}
        let (a,va)=&self.keys[j-1];if j==self.keys.len()||t==*a{return Ok(va.clone());}
        let(b,vb)=&self.keys[j];if va.len()!=vb.len(){return Err(bad("Changing USD joint array cardinality"));}
        let f=(t-a)/(b-a);Ok(va.iter().zip(vb).map(|(&x,&y)|interp(x,y,f)).collect())
    }
    pub fn linear(&self,t:f64)->Result<Vec<[f64;N]>,AetherError>{
        self.sample_with(t,|x,y,k|std::array::from_fn(|i|self.round(self.round((1.-k)*x[i])+self.round(k*y[i]))))
    }
}
impl Samples<4>{
    pub fn spherical(&self,t:f64)->Result<Vec<[f64;4]>,AetherError>{
        self.sample_with(t,|a,mut b,k|{let mut dot=(0..4).map(|i|a[i]*b[i]).sum::<f64>();
            if dot<0.{dot=-dot;b=b.map(|v|-v);}
            let angle=dot.clamp(-1.,1.).acos();let s=angle.sin();
            let (wa,wb)=if s.abs()>1e-8{(((1.-k)*angle).sin()/s,(k*angle).sin()/s)}else{(1.-k,k)};
            std::array::from_fn(|i|wa*a[i]+wb*b[i])
        })
    }
}
fn half(b:u16)->f64{
    let e=(b>>10)&31;let f=(b&1023) as f64;
    let v=match e{0=>f*2.0_f64.powi(-24),31 if f==0.=>f64::INFINITY,31=>f64::NAN,
        _=>(1.+f/1024.)*2.0_f64.powi(i32::from(e)-15)};
    if b&0x8000!=0{-v}else{v}
}
fn vals<const N:usize>(d:&[u8],r:u64,quat:bool)->Result<Vec<[f64;N]>,AetherError>{
    if r&REP_ARRAY_BIT==0 || r&REP_INLINE_BIT!=0{return Err(bad("Unsupported USD joint representation"));}
    let tid=((r>>48)&255) as u8;let off=(r&REP_PAYLOAD_MASK) as usize;
    if off==0{return Ok(vec![]);}
    if N==1&&tid==8{let a=crate::usdc_ext::read_f32_array(d,r).ok_or_else(||bad("USD weights array"))?;return Ok(a.into_iter().map(|x|[f64::from(x);N]).collect());}
    if r&REP_COMPRESSED_BIT!=0 {return Err(bad("Unsupported compressed USD joint vector"));}
    let size=match (N,tid,quat){(3,23,false)|(4,16,true)=>8,(3,24,false)|(4,17,true)=>4,(3,25,false)|(4,18,true)=>2,_=>return Err(bad("Unexpected USD joint element type"))};
    let n=usize::try_from(rd_u64(d,off)?).map_err(|_|bad("Joint count"))?;
    if n>1_000_000{return Err(bad("Joint count exceeds limit"));}
    let start=off+8;let bytes=d.get(start..start+n*N*size).ok_or_else(||bad("Truncated joint array"))?;
    let mut out=Vec::with_capacity(n);
    for a in bytes.chunks_exact(N*size){
        let mut v=[0.;N];for (j,f) in a.chunks_exact(size).enumerate(){
            let x=match size{8=>f64::from_le_bytes(f.try_into().unwrap()),4=>f32::from_le_bytes(f.try_into().unwrap()) as f64,_=>half(u16::from_le_bytes(f.try_into().unwrap()))};
            if !x.is_finite(){return Err(bad("Nonfinite USD joint value"));}
            v[if quat{(j+1)%N}else{j}]=x;
        }
        if quat&&v.iter().map(|x|x*x).sum::<f64>()<1e-20{return Err(bad("Degenerate USD quaternion"));}
        out.push(v);
    }Ok(out)
}
type Attributes=BTreeMap<String,BTreeMap<String,u64>>;
fn get<const N:usize>(d:&[u8],props:&Attributes,name:&str,quat:bool,size:usize)->Result<Samples<N>,AetherError>{
    let mut out=Samples::default();let Some(fields)=props.get(name) else{return Ok(out)};
    if let Some(&v)=fields.get("default"){out.set_precision(v)?;out.default=Some(vals(d,v,quat)?);}
    if let Some(&rep)=fields.get("timeSamples"){
        if (rep>>48)&255!=46{return Err(bad("Bad timeSamples type"));}
        let tab=(rep&REP_PAYLOAD_MASK) as usize;let at=tab.checked_add(rd_u64(d,tab)? as usize).ok_or_else(||bad("Time table"))?;
        let times=read_double_array(d,rd_u64(d,at)?)?;let off=(at+8).checked_add(rd_u64(d,at+8)? as usize).ok_or_else(||bad("Sample table"))?;
        let count=rd_u64(d,off)? as usize;
        if count!=times.len()||count>100_000||times.iter().any(|x|!x.is_finite())||times.windows(2).any(|p|p[0]>=p[1]){return Err(bad("Invalid USD sample times"));}
        for(i,t) in times.into_iter().enumerate(){let rep=rd_u64(d,off+8+8*i)?;out.set_precision(rep)?;out.keys.push((t,vals(d,rep,quat)?));}
    }
    if out.default.iter().chain(out.keys.iter().map(|x|&x.1)).any(|x|x.len()!=size){return Err(bad("USD joint or morph count mismatch"));}
    Ok(out)
}
pub fn read(d:&[u8])->Result<Vec<Clip>,AetherError>{
    let h=parse_usdc_header(d)?;let toks=decode_tokens(d,&h)?;let paths=decode_paths(d,&h,&toks)?;
    let fields=decode_fields(d,&h)?;let sets=decode_fieldsets(d,&h)?;let specs=decode_specs(d,&h)?;
    let mut clips=BTreeSet::new();let mut props=Attributes::new();
    for (pi,fs,_) in specs{let path=paths.get(pi).ok_or_else(||bad("Missing path"))?;
        for &idx in sets.get(fs..).ok_or_else(||bad("Missing fieldset"))?.iter().take_while(|i|**i>=0){
            let &(ti,v)=fields.get(idx as usize).ok_or_else(||bad("Missing field"))?;
            let k=toks.get(ti).ok_or_else(||bad("Missing token"))?;
            if !path.contains('.') && k=="typeName" && v&REP_INLINE_BIT!=0 && toks.get((v&REP_PAYLOAD_MASK) as usize).map(String::as_str)==Some("SkelAnimation"){clips.insert(path.clone());}
            else if path.contains('.')&&matches!(k.as_str(),"timeSamples"|"default"){props.entry(path.clone()).or_default().insert(k.clone(),v);}
        }
    }
    let mut result=vec![];for path in clips{
        let token_array=|name:&str|->Result<Vec<String>,AetherError>{let key=format!("{path}.{name}");
            let Some(v)=props.get(&key).and_then(|f|f.get("default")) else{return Ok(vec![])};
            crate::usdc_ext::read_token_array(d,*v,&toks).ok_or_else(||bad("Malformed USD token array"))
        };
        let joints=token_array("joints")?;let blends=token_array("blendShapes")?;
        let translations=get(d,&props,&format!("{path}.translations"),false,joints.len())?;
        let rotations=get(d,&props,&format!("{path}.rotations"),true,joints.len())?;
        let scales=get(d,&props,&format!("{path}.scales"),false,joints.len())?;
        let weights=get(d,&props,&format!("{path}.blendShapeWeights"),false,blends.len())?;
        result.push(Clip{path,joints,blends,translations,rotations,scales,weights});
    }
    Ok(result)
}

/// Sparse USD `BlendShape` target including `inbetweens:<name>` keyframes and `weight` metadata.
#[derive(Clone,Debug)]
pub struct BlendInbetween{pub name:String,pub weight:f64,pub offsets:Vec<[f64;3]>}
#[derive(Clone,Debug)]
pub struct BlendShapePrim{
    pub path:String,
    pub point_indices:Option<Vec<usize>>,
    pub offsets:Vec<[f64;3]>,
    pub inbetweens:Vec<BlendInbetween>,
}
/// Mesh skinning binding carrying `geomBindTransform`, optional joint remapping list,
/// and blendshape target relationship paths.
#[derive(Clone,Debug)]
pub struct MeshSkelBinding{
    pub mesh_path:String,
    pub skeleton_path:Option<String>,
    pub anim_source_path:Option<String>,
    pub skel_joints:Vec<String>,
    pub geom_bind_transform:[[f64;4];4],
    pub element_size:usize,
    pub joint_indices:Vec<i32>,
    pub joint_weights:Vec<f32>,
    pub blend_shape_names:Vec<String>,
    pub blend_shape_targets:Vec<String>,
}
/// Combined USD skeleton, binding, animation, and sparse/in-between blendshape payload.
#[derive(Clone,Debug,Default)]
pub struct SkelSceneData{
    pub bindings:Vec<MeshSkelBinding>,
    pub blend_shapes:BTreeMap<String,BlendShapePrim>,
    pub skel_joints:BTreeMap<String,Vec<String>>,
    pub skel_bind_transforms:BTreeMap<String,Vec<[[f64;4];4]>>,
    pub skel_anim_sources:BTreeMap<String,String>,
}

fn read_vec3f_arr(d:&[u8],r:u64)->Result<Vec<[f64;3]>,AetherError>{
    if r&REP_ARRAY_BIT==0||r&REP_INLINE_BIT!=0||r&REP_COMPRESSED_BIT!=0{
        return Err(bad("Unsupported USD Vec3f array representation"));
    }
    let tid=((r>>48)&255) as u8;
    let elem_sz=match tid{23=>8,24=>4,25=>2,_=>return Err(bad("Expected Vec3 array type"))};
    let off=(r&REP_PAYLOAD_MASK) as usize;
    let n=usize::try_from(rd_u64(d,off)?).map_err(|_|bad("Vec3 count overflow"))?;
    if n>4_000_000{return Err(bad("Vec3 array too large"));}
    let start=off+8;
    let bytes=d.get(start..start+n*3*elem_sz).ok_or_else(||bad("Truncated Vec3 array"))?;
    let mut out=Vec::with_capacity(n);
    for ch in bytes.chunks_exact(3*elem_sz){
        let mut v=[0.;3];
        for (j,f) in ch.chunks_exact(elem_sz).enumerate(){
            let x=match elem_sz{
                8=>f64::from_le_bytes(f.try_into().unwrap()),
                4=>f32::from_le_bytes(f.try_into().unwrap()) as f64,
                _=>half(u16::from_le_bytes(f.try_into().unwrap())),
            };
            if !x.is_finite(){return Err(bad("Non-finite USD Vec3 value"));}
            v[j]=x;
        }
        out.push(v);
    }
    Ok(out)
}

fn read_matrix4d_scalar(d:&[u8],r:u64)->Result<[[f64;4];4],AetherError>{
    if r&REP_ARRAY_BIT!=0||r&REP_INLINE_BIT!=0{return Err(bad(&format!("Invalid Matrix4d scalar rep={r:#x}")));}
    let tid=((r>>48)&255) as u8;
    // OpenUSD Sdf/crateDataTypes.h: Matrix2d = 13, Matrix3d = 14, Matrix4d = 15.
    if tid!=15{return Err(bad(&format!("Expected Matrix4d scalar (tid=15), got tid={tid}")));}
    let off=(r&REP_PAYLOAD_MASK) as usize;
    let b=d.get(off..off+128).ok_or_else(||bad("Truncated Matrix4d"))?;
    let mut m=[[0.;4];4];
    for i in 0..4{for j in 0..4{
        let k=(i*4+j)*8;
        m[i][j]=f64::from_le_bytes(b[k..k+8].try_into().unwrap());
    }}
    Ok(m)
}

fn read_matrix4d_arr_rows(d:&[u8],r:u64)->Result<Vec<[[f64;4];4]>,AetherError>{
    if r&REP_ARRAY_BIT==0||r&REP_INLINE_BIT!=0||r&REP_COMPRESSED_BIT!=0{return Err(bad("Invalid Matrix4d array"));}
    let off=(r&REP_PAYLOAD_MASK) as usize;
    let n=usize::try_from(rd_u64(d,off)?).map_err(|_|bad("Matrix count overflow"))?;
    let start=off+8;
    let b=d.get(start..start+n*128).ok_or_else(||bad("Truncated Matrix4d array"))?;
    let mut out=Vec::with_capacity(n);
    for ch in b.chunks_exact(128){
        let mut m=[[0.;4];4];
        for i in 0..4{for j in 0..4{
            let k=(i*4+j)*8;
            m[i][j]=f64::from_le_bytes(ch[k..k+8].try_into().unwrap());
        }}
        out.push(m);
    }
    Ok(out)
}

fn read_rel_targets(d:&[u8],r:u64,paths:&[String])->Result<Vec<String>,AetherError>{
    if r&(REP_ARRAY_BIT|REP_INLINE_BIT)!=0{return Err(bad("Invalid relationship target"));}
    let mut at=(r&REP_PAYLOAD_MASK) as usize;
    let flags=*d.get(at).ok_or_else(||bad("Truncated relationship flags"))?;at+=1;
    if flags&128!=0{return Err(bad("Unsupported relationship flags"));}
    let mut out=vec![];
    for bit in [2u8,4,32,64,8,16]{
        if flags&bit==0{continue;}
        let n=usize::try_from(rd_u64(d,at)?).map_err(|_|bad("Rel target count"))?;at+=8;
        if n>1_000_000{return Err(bad("Too many rel targets"));}
        for _ in 0..n{
            let idx=u32::from_le_bytes(d.get(at..at+4).ok_or_else(||bad("Truncated rel path"))?.try_into().unwrap()) as usize;
            at+=4;
            let p=paths.get(idx).ok_or_else(||bad("Invalid rel path index"))?;
            if bit==8{out.retain(|x|x!=p);}else if bit!=16&&!out.contains(p){out.push(p.clone());}
        }
    }
    Ok(out)
}

fn read_scalar_f64_meta(d:&[u8],r:u64)->Option<f64>{
    let tid=((r>>48)&255) as u8;
    let inl=r&REP_INLINE_BIT!=0;
    let off=(r&REP_PAYLOAD_MASK) as usize;
    match (tid,inl){
        (8,true)|(9,true)=>Some(f32::from_bits(off as u32) as f64),
        (8,false)=>Some(f32::from_le_bytes(d.get(off..off+4)?.try_into().ok()?) as f64),
        (9,false)=>Some(f64::from_le_bytes(d.get(off..off+8)?.try_into().ok()?)),
        (3,true)|(5,true)=>Some(off as u32 as i32 as f64),
        _=>None,
    }
}

/// Extract `UsdSkel` bindings (`geomBindTransform`, remapped `skel:joints`, `elementSize`,
/// `skel:animationSource`, `skel:blendShapeTargets`) and `BlendShape` prims including sparse
/// `pointIndices` and `inbetweens:<name>` keyframes with `weight` metadata.
pub fn import_skel_bindings_and_shapes(d:&[u8])->Result<SkelSceneData,AetherError>{
    let h=parse_usdc_header(d)?;let toks=decode_tokens(d,&h)?;let paths=decode_paths(d,&h,&toks)?;
    let fields=decode_fields(d,&h)?;let sets=decode_fieldsets(d,&h)?;let specs=decode_specs(d,&h)?;
    let mut prim_types=BTreeMap::<String,String>::new();
    let mut props=BTreeMap::<String,BTreeMap<String,u64>>::new();
    for (pi,fs,_) in specs{
        let path=paths.get(pi).ok_or_else(||bad("Missing path"))?;
        for &idx in sets.get(fs..).ok_or_else(||bad("Missing fieldset"))?.iter().take_while(|i|**i>=0){
            let &(ti,v)=fields.get(idx as usize).ok_or_else(||bad("Missing field"))?;
            let k=toks.get(ti).ok_or_else(||bad("Missing token"))?;
            if !path.contains('.')&&k=="typeName"&&v&REP_INLINE_BIT!=0{
                if let Some(tn)=toks.get((v&REP_PAYLOAD_MASK) as usize){prim_types.insert(path.clone(),tn.clone());}
            }else if path.contains('.'){
                props.entry(path.clone()).or_default().insert(k.clone(),v);
            }
        }
    }
    let mut out=SkelSceneData::default();
    for (path,ty) in &prim_types{
        match ty.as_str(){
            "Skeleton"=>{
                if let Some(&r)=props.get(&format!("{path}.joints")).and_then(|m|m.get("default")){
                    if let Some(j)=crate::usdc_ext::read_token_array(d,r,&toks){out.skel_joints.insert(path.clone(),j);}
                }
                if let Some(&r)=props.get(&format!("{path}.bindTransforms")).and_then(|m|m.get("default")){
                    out.skel_bind_transforms.insert(path.clone(),read_matrix4d_arr_rows(d,r)?);
                }
                if let Some(&r)=props.get(&format!("{path}.skel:animationSource")).and_then(|m|m.get("targetPaths")){
                    if let Some(first)=read_rel_targets(d,r,&paths)?.into_iter().next(){
                        out.skel_anim_sources.insert(path.clone(),first);
                    }
                }
            }
            "BlendShape"=>{
                let offsets=match props.get(&format!("{path}.offsets")).and_then(|m|m.get("default")){
                    Some(&r)=>read_vec3f_arr(d,r)?,
                    None=>vec![],
                };
                let point_indices=match props.get(&format!("{path}.pointIndices")).and_then(|m|m.get("default")){
                    Some(&r)=>{
                        let off=(r&REP_PAYLOAD_MASK) as usize;
                        let ids=crate::usdc::read_int_array(d,off,r&REP_COMPRESSED_BIT!=0)?;
                        Some(ids.into_iter().map(|i|usize::try_from(i).map_err(|_|bad("Negative pointIndex"))).collect::<Result<Vec<_>,_>>()?)
                    }
                    None=>None,
                };
                let prefix=format!("{path}.inbetweens:");
                let mut inbetweens=vec![];
                for (pkey,pfields) in &props{
                    if let Some(iname)=pkey.strip_prefix(&prefix){
                        let Some(&orep)=pfields.get("default") else{continue};
                        let ib_off=read_vec3f_arr(d,orep)?;
                        let weight=pfields.get("weight").and_then(|&wr|read_scalar_f64_meta(d,wr))
                            .ok_or_else(||bad("BlendShape inbetween missing weight metadata"))?;
                        if !weight.is_finite(){return Err(bad("Non-finite inbetween weight"));}
                        if ib_off.len()!=offsets.len(){return Err(bad("Inbetween offset cardinality mismatch"));}
                        inbetweens.push(BlendInbetween{name:iname.to_string(),weight,offsets:ib_off});
                    }
                }
                inbetweens.sort_by(|a,b|a.weight.total_cmp(&b.weight));
                out.blend_shapes.insert(path.clone(),BlendShapePrim{path:path.clone(),point_indices,offsets,inbetweens});
            }
            "Mesh"=>{
                let ji=props.get(&format!("{path}.primvars:skel:jointIndices"));
                let jw=props.get(&format!("{path}.primvars:skel:jointWeights"));
                let bs_names=props.get(&format!("{path}.skel:blendShapes")).and_then(|m|m.get("default"))
                    .and_then(|&r|crate::usdc_ext::read_token_array(d,r,&toks)).unwrap_or_default();
                let bs_targets=match props.get(&format!("{path}.skel:blendShapeTargets")).and_then(|m|m.get("targetPaths")){
                    Some(&r)=>read_rel_targets(d,r,&paths)?,
                    None=>vec![],
                };
                if ji.is_none()&&jw.is_none()&&bs_targets.is_empty(){continue;}
                let mut skeleton_path=None;
                let mut owner=path.as_str();
                while !owner.is_empty(){
                    if let Some(&r)=props.get(&format!("{owner}.skel:skeleton")).and_then(|m|m.get("targetPaths")){
                        skeleton_path=read_rel_targets(d,r,&paths)?.into_iter().next();break;
                    }
                    owner=owner.rsplit_once('/').map_or("",|x|x.0);
                }
                let anim_source_path=props.get(&format!("{path}.skel:animationSource")).and_then(|m|m.get("targetPaths"))
                    .and_then(|&r|read_rel_targets(d,r,&paths).ok()).and_then(|v|v.into_iter().next())
                    .or_else(||skeleton_path.as_ref().and_then(|sp|out.skel_anim_sources.get(sp).cloned()));
                let skel_joints=props.get(&format!("{path}.skel:joints")).and_then(|m|m.get("default"))
                    .and_then(|&r|crate::usdc_ext::read_token_array(d,r,&toks)).unwrap_or_default();
                let geom_bind_transform=match props.get(&format!("{path}.primvars:skel:geomBindTransform")).and_then(|m|m.get("default")){
                    Some(&r)=>read_matrix4d_scalar(d,r)?,
                    None=>[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]],
                };
                let element_size=ji.and_then(|m|m.get("elementSize")).and_then(|&r|read_scalar_f64_meta(d,r)).map(|v|v.max(1.) as usize).unwrap_or(1);
                let joint_indices=if let Some(&r)=ji.and_then(|m|m.get("default")){
                    let off=(r&REP_PAYLOAD_MASK) as usize;
                    crate::usdc::read_int_array(d,off,r&REP_COMPRESSED_BIT!=0)?
                }else{vec![]};
                let joint_weights=if let Some(&r)=jw.and_then(|m|m.get("default")){
                    crate::usdc_ext::read_f32_array(d,r).ok_or_else(||bad("Invalid jointWeights"))?
                }else{vec![]};
                out.bindings.push(MeshSkelBinding{
                    mesh_path:path.clone(),skeleton_path,anim_source_path,skel_joints,
                    geom_bind_transform,element_size,joint_indices,joint_weights,
                    blend_shape_names:bs_names,blend_shape_targets:bs_targets,
                });
            }
            _=>{}
        }
    }
    // Backfill anim_source_path if Mesh was visited before Skeleton in BTreeMap order.
    for b in &mut out.bindings{
        if b.anim_source_path.is_none(){
            if let Some(sp)=&b.skeleton_path{b.anim_source_path=out.skel_anim_sources.get(sp).cloned();}
        }
    }
    Ok(out)
}

/// Evaluate a USD `BlendShape` (including sparse `pointIndices` and piecewise-linear `inbetweens`)
/// at normalized weight `w` using OpenUSD `UsdSkel` semantics.
pub fn apply_blend_shape_inbetween(verts:&mut [[f64;3]],shape:&BlendShapePrim,weight:f64)->Result<(),AetherError>{
    if weight==0.0||shape.offsets.is_empty(){return Ok(());}
    // Build sorted keyframes: inbetweens + full shape at weight = 1.0 (matching OpenUSD).
    let mut keys:Vec<(f64,&[[f64;3]])>=shape.inbetweens.iter().map(|ib|(ib.weight,ib.offsets.as_slice())).collect();
    keys.push((1.0,shape.offsets.as_slice()));
    keys.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut eff=vec![0.0f64;keys.len()];
    let last_neg=keys.iter().rposition(|k|k.0<0.0).map(|i|i as isize).unwrap_or(-1);
    let (mut pi,mut pw,mut ni,mut nw)=(None::<usize>,0.0f64,None::<usize>,0.0f64);
    if weight>0.0{
        if last_neg>=0{let i=last_neg as usize;pi=Some(i);pw=keys[i].0;}
        for i in (last_neg+1) as usize..keys.len(){
            pi=ni;pw=nw;ni=Some(i);nw=keys[i].0;
            if nw>weight{break;}
        }
    }else{
        let start=(last_neg+1) as usize;
        if start<keys.len(){pi=Some(start);pw=keys[start].0;}
        for i in (0..=last_neg).rev(){
            let i=i as usize;pi=ni;pw=nw;ni=Some(i);nw=keys[i].0;
            if nw<weight{break;}
        }
    }
    let delta=nw-pw;
    if delta!=0.0{
        let t=(weight-pw)/delta;
        if let Some(i)=pi{eff[i]=1.0-t;}
        if let Some(i)=ni{eff[i]=t;}
    }
    for (k,&ew) in eff.iter().enumerate(){
        if ew==0.0{continue;}
        let offs=keys[k].1;
        for (i,d) in offs.iter().enumerate(){
            let vi=match &shape.point_indices{Some(pi)=>*pi.get(i).ok_or_else(||bad("Sparse index mismatch"))?,None=>i};
            let dst=verts.get_mut(vi).ok_or_else(||bad("BlendShape pointIndex out of bounds"))?;
            for c in 0..3{dst[c]+=ew*d[c];}
        }
    }
    Ok(())
}

/// Row-vector 4x4 multiply matching OpenUSD `GfMatrix4d` (`p_row * A * B`).
pub fn mat4_mul_row(a:[[f64;4];4],b:[[f64;4];4])->[[f64;4];4]{
    std::array::from_fn(|i|std::array::from_fn(|j|(0..4).map(|k|a[i][k]*b[k][j]).sum()))
}

fn mat4_inv_row(m:[[f64;4];4])->Result<[[f64;4];4],AetherError>{
    // Transpose to column-vector form, invert via cofactor expansion, transpose back.
    let c:[[f64;4];4]=std::array::from_fn(|i|std::array::from_fn(|j|m[j][i]));
    let a=c[0];let b=c[1];let d=c[2];
    let cof=[[b[1]*d[2]-b[2]*d[1],a[2]*d[1]-a[1]*d[2],a[1]*b[2]-a[2]*b[1]],
             [b[2]*d[0]-b[0]*d[2],a[0]*d[2]-a[2]*d[0],a[2]*b[0]-a[0]*b[2]],
             [b[0]*d[1]-b[1]*d[0],a[1]*d[0]-a[0]*d[1],a[0]*b[1]-a[1]*b[0]]];
    let det=(0..3).map(|k|a[k]*cof[k][0]).sum::<f64>();
    if !det.is_finite()||det.abs()<1e-18{return Err(bad("Singular USD bindTransform"));}
    let mut inv=[[0.;4];4];inv[3][3]=1.;
    for i in 0..3{for j in 0..3{inv[i][j]=cof[i][j]/det;}inv[i][3]=-(0..3).map(|k|inv[i][k]*c[k][3]).sum::<f64>();}
    Ok(std::array::from_fn(|i|std::array::from_fn(|j|inv[j][i])))
}

/// Remap joint arrays (arbitrary permutation/subset) and evaluate OpenUSD Linear Blend Skinning
/// using row-vector matrices: `p' = sum_k (w_k / sum_w) * (p * geomBindTransform * inv(skelBind[j_k]) * animWorld[j_k])`.
pub fn remap_and_skin(
    rest_verts:&[[f64;3]],
    skel_joints:&[String],
    skel_bind:&[[[f64;4];4]],
    anim_joints:&[String],
    anim_world:&[[[f64;4];4]],
    binding:&MeshSkelBinding,
)->Result<(Vec<[[f64;4];4]>,Vec<[f64;3]>),AetherError>{
    if skel_joints.len()!=skel_bind.len()||anim_joints.len()!=anim_world.len(){
        return Err(bad("USD joint array length mismatch"));
    }
    let skel_index:BTreeMap<&str,usize>=skel_joints.iter().enumerate().map(|(i,s)|(s.as_str(),i)).collect();
    let anim_index:BTreeMap<&str,usize>=anim_joints.iter().enumerate().map(|(i,s)|(s.as_str(),i)).collect();
    let map_joints=if binding.skel_joints.is_empty(){skel_joints}else{binding.skel_joints.as_slice()};
    let mut skin_mats=Vec::with_capacity(map_joints.len());
    for jname in map_joints{
        let &si=skel_index.get(jname.as_str()).ok_or_else(||bad("Remapped joint missing from Skeleton"))?;
        let inv_bind=mat4_inv_row(skel_bind[si])?;
        let world=if let Some(&ai)=anim_index.get(jname.as_str()){anim_world[ai]}else{skel_bind[si]};
        // Row-vector order: geomBind * inv(skelBind) * animWorld.
        let m=mat4_mul_row(mat4_mul_row(binding.geom_bind_transform,inv_bind),world);
        skin_mats.push(m);
    }
    let k=binding.element_size.max(1);
    if binding.joint_indices.len()!=rest_verts.len()*k||binding.joint_weights.len()!=rest_verts.len()*k{
        return Err(bad("USD skin primvar cardinality mismatch"));
    }
    let mut out=Vec::with_capacity(rest_verts.len());
    for (vi,&p) in rest_verts.iter().enumerate(){
        let mut acc=[0.;3];let mut sum=0.;
        for s in 0..k{
            let ji=usize::try_from(binding.joint_indices[vi*k+s]).map_err(|_|bad("Negative USD jointIndex"))?;
            let w=f64::from(binding.joint_weights[vi*k+s]);
            if !w.is_finite()||w<0.{return Err(bad("Invalid USD jointWeight"));}
            if w==0.{continue;}
            let m=skin_mats.get(ji).ok_or_else(||bad("USD jointIndex out of bounds"))?;
            sum+=w;
            for c in 0..3{acc[c]+=w*(p[0]*m[0][c]+p[1]*m[1][c]+p[2]*m[2][c]+m[3][c]);}
        }
        if sum<=0.{out.push(p);}else{out.push(acc.map(|x|x/sum));}
    }
    Ok((skin_mats,out))
}

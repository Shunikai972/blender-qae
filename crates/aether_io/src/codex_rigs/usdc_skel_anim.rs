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

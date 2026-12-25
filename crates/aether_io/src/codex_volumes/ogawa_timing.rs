//! Explicit uniform, cyclic, and acyclic sampling for native Ogawa archives.
//! All tracks use the shared time sampling index 1; geometric payload is unchanged.
use super::{export_ogawa_hierarchy_with_extras,export_ogawa_stream,OgawaMeshNode,OgawaMeshExtras,OgawaStream};
use aether_core::AetherError;
use std::collections::BTreeMap;
const DATA:u64=1<<63;
const ACYCLIC:f64=f64::MAX/32.;
fn bad()->AetherError{AetherError::InvalidInput("Invalid Ogawa sample clock".into())}
pub enum OgawaSampling<'a>{
    Uniform{first_seconds:f64,period:f64},
    Cyclic{first_cycle:&'a [f64],period:f64},
    Acyclic{times:&'a [f64]},
}
fn clock(s:OgawaSampling<'_>,frames:usize)->Result<Vec<u8>,AetherError>{
    if frames==0||frames>255{return Err(bad())}
    let mut out=Vec::new();let (period,times,acyclic)=match s{
        OgawaSampling::Uniform{first_seconds,period}=>(period,vec![first_seconds],false),
        OgawaSampling::Cyclic{first_cycle,period}=>(period,first_cycle.to_vec(),false),
        OgawaSampling::Acyclic{times}=>(ACYCLIC,times.to_vec(),true),
    };
    if times.is_empty()||times.len()>frames||!period.is_finite()||period<=0.||times.iter().any(|v|!v.is_finite())||
        times.windows(2).any(|p|p[0]>=p[1])||
        if acyclic{times.len()!=frames}else{period>=ACYCLIC||times[times.len()-1]-times[0]>=period||!(times[(frames-1)%times.len()]+period*((frames-1)/times.len()) as f64).is_finite()}{return Err(bad())}
    // constant time sampler 0
    out.extend(1u32.to_le_bytes());out.extend(1f64.to_le_bytes());out.extend(1u32.to_le_bytes());out.extend(0f64.to_le_bytes());
    out.extend((frames as u32).to_le_bytes());out.extend(period.to_le_bytes());out.extend((times.len() as u32).to_le_bytes());for x in times{out.extend(x.to_le_bytes())}Ok(out)
}
fn rebind_clock(mut b:Vec<u8>,clock:Vec<u8>)->Result<Vec<u8>,AetherError>{
    let root=u64::from_le_bytes(b.get(8..16).ok_or_else(bad)?.try_into().unwrap()) as usize;
    let n=u64::from_le_bytes(b.get(root..root+8).ok_or_else(bad)?.try_into().unwrap());
    if n!=6||root.checked_add(8+6*8).is_none_or(|x|x>b.len()){return Err(bad())}
    let offset=b.len() as u64;b.extend((clock.len() as u64).to_le_bytes());b.extend(clock);
    b[root+8+4*8..root+8+5*8].copy_from_slice(&(offset|DATA).to_le_bytes());Ok(b)
}
/// Timed hierarchy and typed attributes. FPS remains metadata for the playback UI.
pub fn export_ogawa_hierarchy_timed(objects:&[OgawaMeshNode<'_>],extras:&BTreeMap<usize,OgawaMeshExtras>,fps:f64,sampling:OgawaSampling<'_>)->Result<Vec<u8>,AetherError>{
    let frames=objects.iter().map(|o|o.meshes.len().max(o.local_abc.len())).max().ok_or_else(bad)?.max(1);
    let timing=clock(sampling,frames)?;let b=export_ogawa_hierarchy_with_extras(objects,extras,fps,0)?;rebind_clock(b,timing)
}
pub fn export_ogawa_stream_timed(name:&str,stream:OgawaStream<'_>,fps:f64,sampling:OgawaSampling<'_>)->Result<Vec<u8>,AetherError>{
    let frames=match stream{OgawaStream::Curves{samples,..}|OgawaStream::Polylines(samples)=>samples.len(),OgawaStream::Points(samples)=>samples.len()};
    let timing=clock(sampling,frames)?;rebind_clock(export_ogawa_stream(name,stream,fps,0)?,timing)
}

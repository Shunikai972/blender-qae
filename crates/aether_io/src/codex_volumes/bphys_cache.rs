//! Blender BPHYSICS basic point caches: standard cloth/particle/soft/rigid
//! record channels, current filtered Zstandard read and uncompressed write.
//! No custom smoke/dynamic paint stream, Boid extra data, LZO/LZMA or unknown
//! legacy compression. Byte transposition/delta filtering is lossless.
use aether_core::AetherError;
use std::{collections::BTreeMap,io::Read};
type Result<T>=std::result::Result<T,AetherError>;
fn bad(s:&str)->AetherError{AetherError::ParseError(format!("BPHYSICS: {s}"))}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum BphysKind{SoftBody=0,Particles=1,Cloth=2,RigidBody=6}
impl BphysKind{fn parse(v:u32)->Result<Self>{match v{0=>Ok(Self::SoftBody),1=>Ok(Self::Particles),2=>Ok(Self::Cloth),6=>Ok(Self::RigidBody),_=>Err(bad("unsupported cache kind/custom header"))}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum BphysChannel{Index=0,Location=1,Velocity=2,Rotation=3,AngularVelocityOrXConst=4,Size=5,Times=6}
impl BphysChannel{
    fn all()->[Self;7]{[Self::Index,Self::Location,Self::Velocity,Self::Rotation,Self::AngularVelocityOrXConst,Self::Size,Self::Times]}
    fn width(self)->usize{match self{Self::Index|Self::Size=>4,Self::Rotation=>16,_=>12}}
    fn empty(self,n:usize)->BphysValues{match self{Self::Index=>BphysValues::U32(Vec::with_capacity(n)),Self::Size=>BphysValues::F32(Vec::with_capacity(n)),Self::Rotation=>BphysValues::Quat4(Vec::with_capacity(n)),_=>BphysValues::Vec3(Vec::with_capacity(n))}}
    fn accepts(self,v:&BphysValues)->bool{matches!((self,v),(Self::Index,BphysValues::U32(_))|(Self::Size,BphysValues::F32(_))|(Self::Rotation,BphysValues::Quat4(_))|(Self::Location|Self::Velocity|Self::AngularVelocityOrXConst|Self::Times,BphysValues::Vec3(_)))}
    fn bit(self)->u32{1<<(self as u32)}
}
#[derive(Clone,Debug)]
pub enum BphysValues{U32(Vec<u32>),F32(Vec<f32>),Vec3(Vec<[f32;3]>),Quat4(Vec<[f32;4]>)}
impl BphysValues{
    pub fn len(&self)->usize{match self{Self::U32(v)=>v.len(),Self::F32(v)=>v.len(),Self::Vec3(v)=>v.len(),Self::Quat4(v)=>v.len()}}
    pub fn is_empty(&self)->bool{self.len()==0}
    fn finite(&self)->bool{match self{Self::U32(_)=>true,Self::F32(v)=>v.iter().all(|x|x.is_finite()),Self::Vec3(v)=>v.iter().flatten().all(|x|x.is_finite()),Self::Quat4(v)=>v.iter().flatten().all(|x|x.is_finite())}}
    fn append(&mut self,raw:&[u8])->Result<()>{
        let f=|i:usize|f32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap());
        // Width validated by channel upstream.
        match self{Self::U32(v)=>v.push(u32::from_le_bytes(raw.try_into().map_err(|_|bad("index width"))?)),Self::F32(v)=>v.push(f(0)),Self::Vec3(v)=>v.push(std::array::from_fn(f)),Self::Quat4(v)=>v.push(std::array::from_fn(f))}Ok(())
    }
    fn put(&self,out:&mut Vec<u8>,i:usize){match self{Self::U32(v)=>out.extend(v[i].to_le_bytes()),Self::F32(v)=>out.extend(v[i].to_le_bytes()),Self::Vec3(v)=>for x in &v[i]{out.extend(x.to_le_bytes())},Self::Quat4(v)=>for x in &v[i]{out.extend(x.to_le_bytes())}}}
}
#[derive(Clone,Debug)]
pub struct BphysFrame{pub kind:BphysKind,pub count:usize,pub channels:BTreeMap<BphysChannel,BphysValues>}
#[derive(Clone,Copy,Debug)]
pub struct BphysBudget{pub max_points:usize,pub max_decoded_bytes:usize}
impl Default for BphysBudget{fn default()->Self{Self{max_points:2_000_000,max_decoded_bytes:128*1024*1024}}}
impl BphysBudget{fn bounded(self)->Self{Self{max_points:self.max_points.min(2_000_000),max_decoded_bytes:self.max_decoded_bytes.min(128*1024*1024)}}}
fn validate(frame:&BphysFrame,b:BphysBudget)->Result<usize>{
    if frame.count>b.max_points||frame.channels.is_empty()||frame.channels.len()>7{return Err(bad("point/channel count budget"))}
    let mut width=0usize;
    for (&c,v) in &frame.channels{if !c.accepts(v)||v.len()!=frame.count||!v.finite(){return Err(bad("invalid typed channel count/value"))}width+=c.width();}
    let size=width.checked_mul(frame.count).ok_or_else(||bad("channel size overflow"))?;
    if size>b.max_decoded_bytes{return Err(bad("decoded byte budget"))}Ok(size)
}
struct Reader<'a>(&'a[u8]);
impl<'a> Reader<'a>{
    fn take(&mut self,n:usize)->Result<&'a[u8]>{let (a,b)=self.0.split_at_checked(n).ok_or_else(||bad("truncated cache"))?;self.0=b;Ok(a)}
    fn word(&mut self)->Result<u32>{Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))}
}
fn unfilter(src:&[u8],count:usize,width:usize)->Result<Vec<u8>>{
    if count.checked_mul(width)!=Some(src.len()){return Err(bad("filtered byte count"))}
    let mut out=vec![0;src.len()];
    for k in 0..width{let mut b=0u8;for j in 0..count{b=b.wrapping_add(src[k*count+j]);out[j*width+k]=b;}}
    Ok(out)
}
/// Screen Zstd frame header before decoder allocation. Current Blender's
/// compressor uses no dictionary and embeds content size; allow absent content
/// size only for bounded ordinary frames, never a large window.
fn zstd(src:&[u8],expected:usize,budget:usize)->Result<Vec<u8>>{
    let mut r=Reader(src);
    if r.take(4)?!=[0x28,0xb5,0x2f,0xfd]{return Err(bad("Zstd frame magic"))}
    let desc=r.take(1)?[0];if desc&0x18!=0{return Err(bad("Zstd reserved header bits"))}
    let single=desc&0x20!=0;
    let window=if single{None}else{let d=r.take(1)?[0];let base=1u64<<(10+(d>>3) as u64);Some(base+(base/8)*(d&7) as u64)};
    let nd=[0,1,2,4][(desc&3) as usize];
    if r.take(nd)?.iter().any(|&v|v!=0){return Err(bad("Zstd dictionary unsupported"))}
    let nf=match desc>>6{0=>usize::from(single),1=>2,2=>4,_=>8};
    let size=r.take(nf)?.iter().enumerate().fold(0u64,|acc,(i,&v)|acc|((v as u64)<<(8*i)))+if nf==2{256}else{0};
    if nf!=0&&size!=expected as u64{return Err(bad("Zstd embedded content size"))}
    if window.unwrap_or(size)>budget as u64||expected>budget{return Err(bad("Zstd window/decoded budget"))}
    let mut input=src;
    let mut decoder=ruzstd::decoding::StreamingDecoder::new(&mut input).map_err(|_|bad("Zstd frame"))?;
    let mut out=Vec::new();(&mut decoder).take(expected as u64+1).read_to_end(&mut out).map_err(|_|bad("Zstd payload"))?;
    if desc&4!=0{let got=decoder.decoder.get_checksum_from_data().ok_or_else(||bad("Zstd missing checksum"))?;if decoder.decoder.get_calculated_checksum()!=Some(got){return Err(bad("Zstd checksum"))}}
    drop(decoder);if !input.is_empty()||out.len()!=expected{return Err(bad("Zstd frame length"))}Ok(out)
}
/// Current Blender filtered-Zstd compressed point-cache or uncompressed point
/// records. BPHYS frame number is external (filename), never inferred.
pub fn read_bphys(data:&[u8],budget:BphysBudget)->Result<BphysFrame>{
    let b=budget.bounded();if data.len()>256*1024*1024{return Err(bad("file size cap"))}
    let mut r=Reader(data);if r.take(8)?!=b"BPHYSICS"{return Err(bad("magic"))}
    let typeflags=r.word()?;let kind=BphysKind::parse(typeflags&0xffff)?;
    if typeflags&!0x1ffff!=0{return Err(bad("unsupported extra data/header flags"))}
    let compressed=typeflags&0x10000!=0;
    let count=r.word()? as usize;let mask=r.word()?;
    if count>b.max_points||mask==0||mask&!0x7f!=0{return Err(bad("point/channel mask/boid budget"))}
    let kinds:Vec<_>=BphysChannel::all().into_iter().filter(|c|mask&c.bit()!=0).collect();
    let width:usize=kinds.iter().map(|c|c.width()).sum();
    if count.checked_mul(width).is_none_or(|x|x>b.max_decoded_bytes){return Err(bad("decoded byte budget"))}
    let mut channels=BTreeMap::new();for &c in &kinds{channels.insert(c,c.empty(count));}
    if compressed{
        for c in kinds{
            let expected=count*c.width();let marker=r.take(1)?[0];
            let raw=match marker{
                0=>r.take(expected)?.to_vec(),
                3=>{let n=r.word()? as usize;if n==0{if expected!=0{return Err(bad("empty compressed channel"))}vec![]}else{let x=zstd(r.take(n)?,expected,b.max_decoded_bytes)?;unfilter(&x,count,c.width())?}}
                1|2=>return Err(bad("deprecated LZO/LZMA compression unsupported")),
                4|8=>return Err(bad("unfiltered legacy Zstd compression not validated")),
                _=>return Err(bad("unknown compression marker"))
            };
            for v in raw.chunks_exact(c.width()){channels.get_mut(&c).unwrap().append(v)?;}
        }
    }else{
        for _ in 0..count{for &c in &kinds{channels.get_mut(&c).unwrap().append(r.take(c.width())?)?}}
    }
    if !r.0.is_empty(){return Err(bad("trailing cache bytes"))}
    let frame=BphysFrame{kind,count,channels};validate(&frame,b)?;Ok(frame)
}
/// Writes standard uncompressed BPHYSICS point records preserving every typed
/// channel and finite IEEE float bit pattern; no compression/extra data flag.
pub fn write_raw_bphys(frame:&BphysFrame,budget:BphysBudget)->Result<Vec<u8>>{
    let size=validate(frame,budget.bounded())?;let mut out=Vec::with_capacity(size+20);
    out.extend(b"BPHYSICS");out.extend((frame.kind as u32).to_le_bytes());out.extend((frame.count as u32).to_le_bytes());
    let mask=frame.channels.keys().map(|c|c.bit()).fold(0u32,|a,b|a|b);out.extend(mask.to_le_bytes());
    for i in 0..frame.count{for v in frame.channels.values(){v.put(&mut out,i)}}
    Ok(out)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn raw_typed_cache_layout_signed_zero_and_negative_cases(){
        let mut channels=BTreeMap::new();channels.insert(BphysChannel::Location,BphysValues::Vec3(vec![[1.,-0.,3.],[4.,5.,6.]]));channels.insert(BphysChannel::Rotation,BphysValues::Quat4(vec![[1.,0.,0.,0.],[0.5,-0.5,0.5,0.5]]));channels.insert(BphysChannel::Index,BphysValues::U32(vec![u32::MAX,17]));
        let f=BphysFrame{kind:BphysKind::Particles,count:2,channels};let b=write_raw_bphys(&f,Default::default()).unwrap();
        assert_eq!(&b[..8],b"BPHYSICS");assert_eq!(&b[20..24],&u32::MAX.to_le_bytes());
        let r=read_bphys(&b,Default::default()).unwrap();assert_eq!(r.count,2);let BphysValues::Vec3(p)=&r.channels[&BphysChannel::Location] else{unreachable!()};assert_eq!(p[0][1].to_bits(),(-0.0f32).to_bits());
        assert_eq!(write_raw_bphys(&r,Default::default()).unwrap(),b);
        assert!(read_bphys(&b[..b.len()-1],Default::default()).is_err());
        assert!(read_bphys(&b,BphysBudget{max_points:1,..Default::default()}).is_err());
        let mut corrupt=b.clone();corrupt[17]|=1;assert!(read_bphys(&corrupt,Default::default()).is_err());
        let mut extra=b.clone();extra[10]|=2;assert!(read_bphys(&extra,Default::default()).is_err());
    }
    #[test]
    fn delta_transpose_wrap_and_zstd_limits(){
        assert_eq!(unfilter(&[250,10,246,1,255,1],3,2).unwrap(),vec![250,1,4,0,250,1]);
        assert!(unfilter(&[1,2],2,2).is_err());
        // Zstd valid magic, no dictionary, non-single segment, very large window.
        let bad_window=[0x28,0xb5,0x2f,0xfd,0,0xf8];
        assert!(zstd(&bad_window,3,1024).is_err());
        let mut b=b"BPHYSICS".to_vec();b.extend(0x10002u32.to_le_bytes());b.extend(1u32.to_le_bytes());b.extend(2u32.to_le_bytes());
        for v in [1,2,4,8,255]{let mut c=b.clone();c.push(v);assert!(read_bphys(&c,Default::default()).is_err());}
    }
}

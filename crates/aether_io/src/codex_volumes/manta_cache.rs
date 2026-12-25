//! Mantaflow's 3D UNI cache (MNT3 grid, PB02 particles, PD01 particle attributes).
//! Layout reference: Blender extern/mantaflow/preprocessed/fileio/iogrids.cpp and ioparticles.cpp.
//! Bounded single-member gzip with checked length/CRC; no external executable required.
use aether_core::AetherError;
const HEADER:usize=292;
const LIMIT:usize=128*1024*1024;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("Mantaflow UNI: {s}"))}
fn crc(data:&[u8])->u32{let mut c=0xffff_ffffu32;for &b in data{c^=b as u32;for _ in 0..8{c=(c>>1)^((0u32.wrapping_sub(c&1))&0xedb8_8320)}}!c}
fn u32at(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i+4)?.try_into().ok()?))}
fn i32at(b:&[u8],i:usize)->Option<i32>{Some(u32at(b,i)? as i32)}
fn f32at(b:&[u8],i:usize)->Option<f32>{let v=f32::from_bits(u32at(b,i)?);v.is_finite().then_some(v)}
fn gunzip(b:&[u8])->Result<Vec<u8>,AetherError>{
    if b.len()<18||b.len()>LIMIT||b[0..3]!=[0x1f,0x8b,8]||b[3]&0xe0!=0{return Err(bad("gzip header"))}
    let end=b.len()-8;let flag=b[3];let mut i=10;
    if flag&4!=0{let n=u16::from_le_bytes(b.get(i..i+2).ok_or_else(||bad("extra header"))?.try_into().unwrap()) as usize;i+=2+n;}
    for f in [8,16]{if flag&f!=0{let count=b.get(i..end).and_then(|b|b.iter().position(|&x|x==0)).ok_or_else(||bad("gzip string"))?;i+=count+1;}}
    if flag&2!=0{if i+2>end{return Err(bad("header CRC"))}let h=u16::from_le_bytes(b[i..i+2].try_into().unwrap());if h!=crc(&b[..i]) as u16{return Err(bad("header CRC"))}i+=2;}
    let n=u32at(b,end+4).ok_or_else(||bad("trailer"))? as usize;if n>LIMIT||n<HEADER||i>=end{return Err(bad("expanded size or truncated stream"))}
    let out=crate::inflate_raw(&b[i..end],n)?;
    if out.len()!=n||Some(crc(&out))!=u32at(b,end){return Err(bad("gzip trailer mismatch"))}Ok(out)
}
fn gzip(b:&[u8])->Vec<u8>{let z=crate::zlib_compress_fixed_lz77(b);let mut out=vec![0x1f,0x8b,8,0,0,0,0,0,0,255];out.extend_from_slice(&z[2..z.len()-4]);out.extend(crc(b).to_le_bytes());out.extend((b.len() as u32).to_le_bytes());out}
#[derive(Clone,Debug,PartialEq)]
pub struct UniHeader{pub resolution:[u32;3],pub info:Vec<u8>,pub timestamp:u64}
#[derive(Clone,Debug,PartialEq)]
pub struct UniParticle{pub position:[f32;3],pub flags:i32}
#[derive(Clone,Debug,PartialEq)]
pub enum UniGridValues{Int(Vec<i32>),Scalar(Vec<f32>),Vec3(Vec<[f32;3]>)}
#[derive(Clone,Debug,PartialEq)]
pub enum UniParticleValues{
    /// PD01 omits a subtype for 4-byte values, so preserve raw words rather than guessing int/float.
    Words(Vec<u32>),
    Vec3(Vec<[f32;3]>)
}
#[derive(Clone,Debug,PartialEq)]
pub enum MantaUni{
    Grid{header:UniHeader,grid_type:u32,values:UniGridValues},
    Particles{header:UniHeader,particles:Vec<UniParticle>},
    ParticleAttribute{header:UniHeader,values:UniParticleValues}
}
fn dims_allow(d:[u32;3])->Option<usize>{let n=d.iter().try_fold(1usize,|x,&v|x.checked_mul(v as usize))?;(d.iter().all(|&x|x>0)&&n<=LIMIT/4).then_some(n)}
fn vec3(b:&[u8],i:usize)->Option<[f32;3]>{Some([f32at(b,i)?,f32at(b,i+4)?,f32at(b,i+8)?])}
fn exact_len(count:usize,width:usize,actual:usize)->bool{count.checked_mul(width).is_some_and(|n|n==actual)}
pub fn read_manta_uni(bytes:&[u8])->Result<MantaUni,AetherError>{let b=gunzip(bytes)?;decode_manta_uni(&b).ok_or_else(||bad("data layout, type, count or invalid sample"))}
fn decode_manta_uni(b:&[u8])->Option<MantaUni>{
    if b.len()<HEADER{return None}
    let timestamp=u64::from_le_bytes(b[284..292].try_into().ok()?);let width=u32at(b,24)? as usize;let elem=u32at(b,20)?;let payload=&b[HEADER..];
    if &b[..4]==b"MNT3"{
        let resolution=[u32at(b,4)?,u32at(b,8)?,u32at(b,12)?];let count=dims_allow(resolution)?;
        if u32at(b,280)?!=0||!exact_len(count,width,payload.len()){return None}
        let header=UniHeader{resolution,info:b[28..280].to_vec(),timestamp};
        let values=match (elem,width){
            (0,4)=>UniGridValues::Int((0..count).map(|i|i32at(payload,i*4)).collect::<Option<_>>()?),
            (1,4)=>UniGridValues::Scalar((0..count).map(|i|f32at(payload,i*4)).collect::<Option<_>>()?),
            (2,12)=>UniGridValues::Vec3((0..count).map(|i|vec3(payload,i*12)).collect::<Option<_>>()?),
            _=>return None
        };
        return Some(MantaUni::Grid{header,grid_type:u32at(b,16)?,values})
    }
    let count=u32at(b,4)? as usize;let resolution=[u32at(b,8)?,u32at(b,12)?,u32at(b,16)?];dims_allow(resolution)?;
    if !exact_len(count,width,payload.len())||count>4_194_304{return None}
    let header=UniHeader{resolution,info:b[28..284].to_vec(),timestamp};
    match (&b[..4],elem,width){
        (b"PB02",0,16)=>{let particles=(0..count).map(|i|Some(UniParticle{position:vec3(payload,i*16)?,flags:i32at(payload,i*16+12)?})).collect::<Option<_>>()?;Some(MantaUni::Particles{header,particles})}
        (b"PD01",1,4)=>Some(MantaUni::ParticleAttribute{header,values:UniParticleValues::Words((0..count).map(|i|u32at(payload,i*4)).collect::<Option<_>>()?)}),
        (b"PD01",1,12)=>Some(MantaUni::ParticleAttribute{header,values:UniParticleValues::Vec3((0..count).map(|i|vec3(payload,i*12)).collect::<Option<_>>()?)}),
        _=>None
    }
}
/// Serialize exactly the real 3D UNI record families. The caller must choose the
/// grid bitfield; the source gridType is preserved on transcode. This does not
/// synthesize Blender's separate domain config, secondary particle or mesh caches.
pub fn write_manta_uni(record:&MantaUni)->Result<Vec<u8>,AetherError>{
    fn push(o:&mut Vec<u8>,x:u32){o.extend(x.to_le_bytes());}
    fn vector(o:&mut Vec<u8>,x:[f32;3])->Result<(),AetherError>{for v in x{if !v.is_finite(){return Err(bad("nonfinite vector"))}push(o,v.to_bits())}Ok(())}
    let mut out=Vec::new();let h;let is_grid;
    let (count,width)=match record{
        MantaUni::Grid{header,grid_type,values}=>{
            h=header;is_grid=true;out.extend(b"MNT3");for x in h.resolution{push(&mut out,x)}push(&mut out,*grid_type);
            let (n,w,e)=match values{UniGridValues::Int(v)=>(v.len(),4,0),UniGridValues::Scalar(v)=>(v.len(),4,1),UniGridValues::Vec3(v)=>(v.len(),12,2)};
            if dims_allow(h.resolution)!=Some(n){return Err(bad("grid dimensions"))}push(&mut out,e);push(&mut out,w as u32);(n,w)
        }
        MantaUni::Particles{header,particles}=>{
            h=header;is_grid=false;out.extend(b"PB02");let n=particles.len();if n>4_194_304{return Err(bad("particle count"))}push(&mut out,n as u32);for x in h.resolution{push(&mut out,x)}push(&mut out,0);push(&mut out,16);(n,16)
        }
        MantaUni::ParticleAttribute{header,values}=>{
            h=header;is_grid=false;out.extend(b"PD01");let (n,w)=match values{UniParticleValues::Words(v)=>(v.len(),4),UniParticleValues::Vec3(v)=>(v.len(),12)};
            if n>4_194_304{return Err(bad("particle count"))}push(&mut out,n as u32);for x in h.resolution{push(&mut out,x)}push(&mut out,1);push(&mut out,w as u32);(n,w)
        }
    };
    if dims_allow(h.resolution).is_none()||count.checked_mul(width).and_then(|n|n.checked_add(HEADER)).is_none_or(|n|n>LIMIT){return Err(bad("cache bounds"))}
    let info=if is_grid{252}else{256};if h.info.len()>info{return Err(bad("build info length"))}
    out.extend(&h.info);out.resize(28+info,0);if is_grid{push(&mut out,0)}out.extend(h.timestamp.to_le_bytes());debug_assert_eq!(out.len(),HEADER);
    match record{
        MantaUni::Grid{values,..}=>match values{UniGridValues::Int(v)=>for &x in v{push(&mut out,x as u32)},UniGridValues::Scalar(v)=>for &x in v{if !x.is_finite(){return Err(bad("nonfinite scalar"))}push(&mut out,x.to_bits())},UniGridValues::Vec3(v)=>for &x in v{vector(&mut out,x)?}},
        MantaUni::Particles{particles,..}=>for p in particles{vector(&mut out,p.position)?;push(&mut out,p.flags as u32)},
        MantaUni::ParticleAttribute{values,..}=>match values{UniParticleValues::Words(v)=>for &x in v{push(&mut out,x)},UniParticleValues::Vec3(v)=>for &x in v{vector(&mut out,x)?}}
    }
    Ok(gzip(&out))
}

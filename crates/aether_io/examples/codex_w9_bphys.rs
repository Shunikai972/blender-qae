use aether_io::vdb_dense::bphys_cache::{read_bphys,write_raw_bphys,BphysKind,BphysChannel,BphysValues,BphysBudget};
use std::{path::Path,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let d=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&d);
 for (label,kind,cache,name,count) in [("cloth",BphysKind::Cloth,"blendcache_cloth","ProofCloth",16usize),("soft",BphysKind::SoftBody,"blendcache_soft","ProofSoft",8usize)]{
  let src=d.join("original").join(label).join(cache);let out=d.join("native").join(label);fs::create_dir_all(&out)?;
  for f in 1..=6{
   let fname=format!("{name}_{f:06}_00.bphys");let bytes=fs::read(src.join(&fname))?;
   let mut frame=read_bphys(&bytes,Default::default())?;assert_eq!(frame.kind,kind);assert_eq!(frame.count,count);
   let expect=if kind==BphysKind::Cloth{3}else{2};assert_eq!(frame.channels.len(),expect);
   let raw=write_raw_bphys(&frame,Default::default())?;assert_ne!(raw,bytes);
   assert_eq!(write_raw_bphys(&read_bphys(&raw,Default::default())?,Default::default())?,raw);
   fs::write(out.join(&fname),raw)?;
   if label=="cloth"&&f==1{
    for marker in [1,2,4,8,255]{let mut x=bytes.clone();x[20]=marker;assert!(read_bphys(&x,Default::default()).is_err());}
    assert!(read_bphys(&bytes[..bytes.len()-1],Default::default()).is_err());assert!(read_bphys(&bytes,BphysBudget{max_points:count-1,..Default::default()}).is_err());
    let mut x=bytes.clone();x[10]|=2;assert!(read_bphys(&x,Default::default()).is_err());
   }
   if label=="cloth"&&f==3{
    let BphysValues::Vec3(p)=frame.channels.get_mut(&BphysChannel::Location).ok_or("locations")? else{return Err("location type".into())};
    p[3][2]+=0.125;fs::write(d.join("negative.bphys"),write_raw_bphys(&frame,Default::default())?)?;
   }
  }
 }
 Ok(())
}

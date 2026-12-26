#![forbid(unsafe_code)]
//! Linear DPX v2 RGB10, filled method A. Rows in memory start at the bottom.
//! Samples are integer code values. No display transform is applied.
#[derive(Debug,PartialEq)]
pub struct DpxRgb10 {
 pub width:u32, pub height:u32, pub pixels:Vec<[u16;3]>
}
type Result<T> = std::result::Result<T,&'static str>;
fn count(w:u32,h:u32)->Result<usize>{
 let n=u64::from(w)*u64::from(h);
 if n==0 || n> (u32::MAX as u64-8192)/4 {return Err("invalid DPX dimensions")}
 Ok(n as usize)
}
impl DpxRgb10{
 pub fn decode(b:&[u8])->Result<Self>{
 if b.len()<1664 || &b[..4]!=b"XPDS" || &b[8..12]!=b"V2.0" {return Err("expected little-endian DPX v2")}
 let word=|i:usize|u32::from_le_bytes(b[i..i+4].try_into().unwrap());
 if word(768)!=65536 || word(780)!=0 || b[800..808]!=[50,2,0,10,1,0,0,0] || word(812)!=0 || word(816)!=0 {
 return Err("unsupported DPX element, orientation or padding")}
 let (width,height)=(word(772),word(776));
 let n=count(width,height)?;
 let offset=word(808) as usize;
 if offset<1664 || offset!=word(4) as usize || offset%4!=0 || word(16) as usize!=b.len() || b.len().saturating_sub(offset)<4*n {return Err("invalid DPX extent")}
 let mut pixels=Vec::new();
 pixels.try_reserve_exact(n).map_err(|_|"DPX allocation")?;
 for row in b[offset..offset+4*n].rchunks_exact(width as usize*4){
 for p in row.chunks_exact(4){
 let v=u32::from_le_bytes(p.try_into().unwrap());
 pixels.push([22,12,2].map(|s|((v>>s)&1023) as u16));
 }}
 Ok(Self{width,height,pixels})
 }
 pub fn encode(&self)->Result<Vec<u8>>{
 let n=count(self.width,self.height)?;
 if n!=self.pixels.len() || self.pixels.iter().flatten().any(|&v|v>1023){return Err("invalid RGB10 pixels")}
 let len=8192+n*4;
 let mut b=Vec::new();
 b.try_reserve_exact(len).map_err(|_|"DPX allocation")?;
 b.resize(8192,0);
 b[..4].copy_from_slice(b"XPDS");
 b[8..12].copy_from_slice(b"V2.0");
 for (i,v) in [(4,8192),(16,len as u32),(24,1664),(28,384),(32,6144),(660,u32::MAX),(768,65536),(772,self.width),(776,self.height),(792,1023),(796,1023f32.to_bits()),(808,8192)]{
 b[i..i+4].copy_from_slice(&v.to_le_bytes());
 }
 b[800..808].copy_from_slice(&[50,2,0,10,1,0,0,0]);
 for row in self.pixels.rchunks_exact(self.width as usize){
 for &[r,g,blue] in row{
 let v=(u32::from(r)<<22)|(u32::from(g)<<12)|(u32::from(blue)<<2);
 b.extend_from_slice(&v.to_le_bytes());
 }}
 Ok(b)
 }
}
#[cfg(test)]
mod tests{
use super::*;
fn sample()->DpxRgb10{DpxRgb10{width:1,height:2,pixels:vec![[1023,0,1],[2,511,3]]}}
#[test] fn orientation(){let b=sample().encode().unwrap();assert_eq!(&b[8192..8196],&0x009ff00cu32.to_le_bytes());assert_eq!(DpxRgb10::decode(&b).unwrap(),sample());}
#[test] fn malformed(){let b=sample().encode().unwrap();for i in [0,4,16,768,772,776,780,800,803,804,806,808,812,816]{let mut v=b.clone();v[i]^=1;assert!(DpxRgb10::decode(&v).is_err());}assert!(DpxRgb10::decode(&b[..8199]).is_err());}
#[test] fn range(){let mut x=sample();x.pixels[0][1]=1024;assert!(x.encode().is_err());x.width=u32::MAX;assert!(x.encode().is_err());}
}

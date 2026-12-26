#![forbid(unsafe_code)]
//! Bounded non-interlaced PNG RGB8/RGBA8 decoder. Reuse AETHER's checked zlib
//! kernel; no external process or new dependency. Return actual bottom-up RGBA
//! f32 byte-normalized pixels used by the existing Wave142 image datablocks.
use aether_core::AetherError;
use std::io::Read;
use std::path::{Path,PathBuf};
use std::fs::{self,File};
pub(crate) type Pixels=(u32,u32,Vec<[f32;4]>,bool);
pub(crate) const MAX_PIXELS:usize=1_048_576;
const MAX_INPUT:usize=16*1024*1024;
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn crc(data:&[u8])->u32{
    let mut c=0xffff_ffffu32;
    for &b in data{c^=b as u32;for _ in 0..8{c=if c&1==1{(c>>1)^0xedb8_8320}else{c>>1};}}
    !c
}
fn paeth(a:u8,b:u8,c:u8)->u8{
    let (a,b,c)=(a as i32,b as i32,c as i32);let p=a+b-c;
    let (pa,pb,pc)=((p-a).abs(),(p-b).abs(),(p-c).abs());
    if pa<=pb&&pa<=pc{a as u8}else if pb<=pc{b as u8}else{c as u8}
}
fn be(b:&[u8])->u32{u32::from_be_bytes(b.try_into().expect("checked four-byte field"))}
pub(crate) fn decode(bytes:&[u8])->Result<Pixels,AetherError>{
    if bytes.len()>MAX_INPUT||bytes.get(..8)!=Some(b"\x89PNG\r\n\x1a\n".as_slice()){return Err(err("Only bounded PNG file input supported"))}
    let mut i=8usize;let mut shape=None;let mut z=Vec::new();let mut ended=false;let mut chunks=0usize;let mut idat=false;let mut after_idat=false;
    while i<bytes.len(){
        chunks+=1;if chunks>1000{return Err(err("PNG chunk count budget exceeded"))}
        if bytes.len()-i<12{return Err(err("Truncated PNG chunk"))}
        let n=be(&bytes[i..i+4]) as usize;
        let base=i+4;let end=base.checked_add(4).and_then(|v|v.checked_add(n)).ok_or_else(||err("PNG length overflow"))?;
        if end>bytes.len()-4{return Err(err("Truncated PNG chunk payload"))}
        let tag=&bytes[base..base+4];let data=&bytes[base+4..end];
        if crc(&bytes[base..end])!=be(&bytes[end..end+4]){return Err(err("PNG CRC mismatch"))}
        if chunks==1&&tag!=b"IHDR"{return Err(err("PNG IHDR must be first"))}
        if idat&&tag!=b"IDAT"&&tag!=b"IEND"{after_idat=true;}
        match tag{
            b"IHDR"=>{
                if chunks!=1||data.len()!=13{return Err(err("Duplicate/invalid PNG IHDR"))}
                let (w,h)=(be(&data[..4]),be(&data[4..8]));
                if w==0||h==0||(w as usize).checked_mul(h as usize).is_none_or(|v|v>MAX_PIXELS)||
                    data[8]!=8||!matches!(data[9],2|6)||data[10]!=0||data[11]!=0||data[12]!=0{
                    return Err(err("Only bounded RGB/RGBA8 non-interlaced PNG supported"))
                }
                shape=Some((w,h,if data[9]==2{3usize}else{4}));
            }
            b"IDAT"=>{
                if shape.is_none()||after_idat{return Err(err("PNG IDAT ordering invalid"))}
                idat=true;z.extend_from_slice(data);
            }
            b"IEND"=>{
                if !idat||n!=0||end+4!=bytes.len(){return Err(err("Invalid PNG end or trailing bytes"))}ended=true;
            }
            // Only metadata that can be ignored without altering pixel bytes.
            b"tEXt"|b"zTXt"|b"iTXt"|b"pHYs"|b"tIME"=>{}
            b"sRGB"=>{if data.len()!=1||data[0]>3{return Err(err("Invalid PNG sRGB chunk"))}}
            b"gAMA"=>{if n!=4||be(data)==0{return Err(err("Invalid PNG gamma metadata"))}}
            b"cHRM"=>{if n!=32{return Err(err("Invalid PNG chromaticity metadata"))}}
            _=>return Err(err("Unsupported PNG palette/transparency/profile/extension chunk"))
        }
        i=end+4;
        if ended{break}
    }
    let (w,h,channels)=shape.ok_or_else(||err("Missing PNG IHDR"))?;
    if !ended||z.len()<6||z[1]&0x20!=0{return Err(err("Incomplete PNG or zlib dictionary unsupported"))}
    let (uw,uh)=(w as usize,h as usize);let stride=uw*channels;
    let expected=(stride+1)*uh;
    let raw=aether_io::zlib_decompress(&z,expected)?;
    if raw.len()!=expected{return Err(err("PNG decompressed scanline size mismatch"))}
    let mut prev=vec![0u8;stride];let mut row=vec![0u8;stride];let mut out=vec![[0f32;4];uw*uh];
    for y in 0..uh{
        let start=y*(stride+1);let filter=raw[start];if filter>4{return Err(err("Unknown PNG row filter"))}
        for j in 0..stride{
            let a=if j<channels{0}else{row[j-channels]};let b=prev[j];let c=if j<channels{0}else{prev[j-channels]};
            let prediction=match filter{0=>0,1=>a,2=>b,3=>((a as u16+b as u16)/2) as u8,4=>paeth(a,b,c),_=>unreachable!()};
            row[j]=raw[start+1+j].wrapping_add(prediction);
        }
        for x in 0..uw{
            let j=x*channels;let alpha=if channels==4{row[j+3]}else{255};
            out[(uh-1-y)*uw+x]=[row[j] as f32/255.,row[j+1] as f32/255.,row[j+2] as f32/255.,alpha as f32/255.];
        }
        std::mem::swap(&mut prev,&mut row);
    }
    Ok((w,h,out,false))
}

pub(crate) fn path(root:&Path,rel:&str)->Result<PathBuf,AetherError>{
    let io=|e:std::io::Error|AetherError::IoError(e.to_string());
    if rel.is_empty()||rel.contains(['\0',':']){return Err(err("Explicit workspace-relative PNG filepath required"))}
    let root=fs::canonicalize(root).map_err(io)?;
    let path=fs::canonicalize(crate::ops_wave151::resolve_workspace_path(&root,rel)?).map_err(io)?;
    if !path.starts_with(&root)||!fs::metadata(&path).map_err(io)?.is_file(){return Err(err("Canonical PNG escapes workspace or is not regular file"))}
    if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("png")){return Err(err("Only explicit PNG source supported"))}
    Ok(path)
}
pub(crate) fn load(root:&Path,rel:&str)->Result<(Pixels,PathBuf),AetherError>{
    let path=path(root,rel)?;
    let io=|e:std::io::Error|AetherError::IoError(e.to_string());
    let mut data=Vec::new();File::open(&path).map_err(io)?.take((MAX_INPUT+1) as u64).read_to_end(&mut data).map_err(io)?;
    if data.len()>MAX_INPUT{return Err(err("PNG file byte budget exceeded"))}
    Ok((decode(&data)?,path))
}

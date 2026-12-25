//! Bounded uncompressed AVI DIB/BI_RGB24 decoder. Native silent video only.
//! Rows are bottom-up RGB24, matching Blender's byte-buffer orientation.
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct AviMovie{
    pub width:u32,pub height:u32,pub fps_rate:u32,pub fps_scale:u32,
    frames:Vec<Vec<u8>>,
}
const MAX_INPUT:usize=32*1024*1024;
const MAX_FRAMES:usize=2048;
#[derive(Clone,Copy)]
struct Chunk<'a>{tag:[u8;4],bytes:&'a[u8]}
fn u32at(b:&[u8],i:usize)->Result<u32,String>{
    Ok(u32::from_le_bytes(b.get(i..i+4).ok_or("Truncated AVI u32")?.try_into().unwrap()))
}
fn i32at(b:&[u8],i:usize)->Result<i32,String>{Ok(u32at(b,i)? as i32)}
fn u16at(b:&[u8],i:usize)->Result<u16,String>{
    Ok(u16::from_le_bytes(b.get(i..i+2).ok_or("Truncated AVI u16")?.try_into().unwrap()))
}
fn chunks(mut b:&[u8],limit:usize)->Result<Vec<Chunk<'_>>,String>{
    let mut result=Vec::new();
    while !b.is_empty(){
        if b.len()<8||result.len()>=limit{return Err("Truncated or oversized AVI chunk inventory".into())}
        let tag=b[..4].try_into().unwrap();
        let size=u32at(b,4)? as usize;
        let end=8usize.checked_add(size).ok_or("AVI chunk overflow")?;
        let padded=end.checked_add(size&1).ok_or("AVI chunk padding overflow")?;
        if padded>b.len(){return Err("Truncated AVI chunk payload/padding".into())}
        result.push(Chunk{tag,bytes:&b[8..end]});b=&b[padded..];
    }
    Ok(result)
}
fn list<'a>(c:Chunk<'a>,kind:&[u8;4],max:usize)->Result<Vec<Chunk<'a>>,String>{
    if c.tag!=*b"LIST"||c.bytes.get(..4)!=Some(kind.as_slice()){return Err("Incorrect AVI list type".into())}
    chunks(&c.bytes[4..],max)
}
fn one<'a>(cs:&[Chunk<'a>],tag:&[u8;4])->Result<Chunk<'a>,String>{
    let mut rows=cs.iter().filter(|c|&c.tag==tag);
    let c=rows.next().ok_or("Missing required AVI chunk")?;
    if rows.next().is_some(){return Err("Duplicate AVI header chunk".into())}
    Ok(*c)
}
fn one_list<'a>(cs:&[Chunk<'a>],kind:&[u8;4])->Result<Chunk<'a>,String>{
    let mut rows=cs.iter().filter(|c|c.tag==*b"LIST"&&c.bytes.get(..4)==Some(kind.as_slice()));
    let c=rows.next().ok_or("Missing required AVI list")?;
    if rows.next().is_some(){return Err("Duplicate required AVI list".into())}
    Ok(*c)
}
impl AviMovie{
    /// Decode exactly one bounded video stream in a flat AVI movi list, no
    /// compressed codecs, audio, OpenDML, indexed seeking, orientation metadata.
    pub fn decode(data:&[u8])->Result<Self,String>{
        if data.len()>MAX_INPUT{return Err("AVI input byte budget exceeded".into())}
        let outer=chunks(data,2)?;
        if outer.len()!=1||outer[0].tag!=*b"RIFF"||outer[0].bytes.get(..4)!=Some(b"AVI ".as_slice()){
            return Err("Not a single RIFF AVI container".into())
        }
        let top=chunks(&outer[0].bytes[4..],64)?;
        for c in &top{
            if c.tag==*b"LIST"{
                if ![b"hdrl".as_slice(),b"movi".as_slice(),b"INFO".as_slice()].contains(&c.bytes.get(..4).unwrap_or(&[])){
                    return Err("Unsupported AVI list (OpenDML/multistream)".into())
                }
            }else if c.tag!=*b"JUNK"&&c.tag!=*b"idx1"{return Err("Unsupported AVI top-level chunk".into())}
        }
        let header=list(one_list(&top,b"hdrl")?,b"hdrl",32)?;
        let main=one(&header,b"avih")?.bytes;
        if main.len()<56||u32at(main,24)?!=1{return Err("AVI must have exactly one video stream".into())}
        if u32at(main,12)? & 0x20 != 0{return Err("AVI requires index-driven playback not supported".into())}
        let num_frames=u32at(main,16)? as usize;
        if num_frames==0||num_frames>MAX_FRAMES{return Err("Invalid or oversized AVI frame count".into())}
        let w=u32at(main,32)?;let h=u32at(main,36)?;
        if w==0||h==0||w>4096||h>4096{return Err("AVI dimensions out of bounds".into())}
        for c in &header{
            if c.tag!=*b"avih"&&c.tag!=*b"JUNK"&&!(c.tag==*b"LIST"&&c.bytes.get(..4)==Some(b"strl".as_slice())){
                return Err("Unsupported AVI extended stream header".into())
            }
        }
        let stream=list(one_list(&header,b"strl")?,b"strl",32)?;
        if header.iter().filter(|c|c.tag==*b"LIST"&&c.bytes.get(..4)==Some(b"strl".as_slice())).count()!=1{
            return Err("Multiple AVI stream headers".into())
        }
        let sh=one(&stream,b"strh")?.bytes;let sf=one(&stream,b"strf")?.bytes;
        if sh.len()<56||sh.get(..4)!=Some(b"vids".as_slice())||!matches!(sh.get(4..8),Some(b"DIB ")|Some(b"\0\0\0\0")){
            return Err("Only uncompressed DIB video stream supported".into())
        }
        let scale=u32at(sh,20)?;let rate=u32at(sh,24)?;
        if scale==0||rate==0||!(1.0..=240.0).contains(&(rate as f64/scale as f64))||u32at(sh,32)? as usize!=num_frames||u32at(sh,28)?!=0{
            return Err("Unsupported AVI timing or inconsistent stream length".into())
        }
        if sf.len()<40||u32at(sf,0)?!=40||i32at(sf,4)?!=w as i32||i32at(sf,8)?!=h as i32
            ||u16at(sf,12)?!=1||u16at(sf,14)?!=24||u32at(sf,16)?!=0{
            return Err("Only bottom-up 24-bit BI_RGB BITMAPINFOHEADER supported".into())
        }
        let row=(w as usize).checked_mul(3).ok_or("AVI row overflow")?;
        let stride=row.checked_add(3).ok_or("AVI stride overflow")? & !3;
        let payload=stride.checked_mul(h as usize).ok_or("AVI frame overflow")?;
        let decoded=row.checked_mul(h as usize).ok_or("AVI decoded frame overflow")?;
        if payload.checked_mul(num_frames).is_none_or(|n|n>MAX_INPUT)||decoded.checked_mul(num_frames).is_none_or(|n|n>MAX_INPUT){
            return Err("AVI decoded frame budget exceeded".into())
        }
        let declared=u32at(sf,20)? as usize;
        if declared!=0&&declared!=payload{return Err("AVI image size inconsistent with DIB row alignment".into())}
        let movi=list(one_list(&top,b"movi")?,b"movi",MAX_FRAMES+32)?;
        let mut frames=Vec::new();
        for c in movi{
            if c.tag==*b"JUNK"{continue}
            if c.tag!=*b"00db"&&c.tag!=*b"00dc"{return Err("Unsupported AVI movi chunk (audio/record/compressed/multistream)".into())}
            if c.bytes.len()!=payload||frames.len()>=num_frames{return Err("AVI video frame payload/count mismatch".into())}
            let mut rgb=Vec::with_capacity(decoded);
            for src in c.bytes.chunks_exact(stride){
                for pix in src[..row].chunks_exact(3){rgb.extend_from_slice(&[pix[2],pix[1],pix[0]]);}
            }
            frames.push(rgb);
        }
        if frames.len()!=num_frames{return Err("AVI frame inventory disagrees with main/stream header".into())}
        Ok(Self{width:w,height:h,fps_rate:rate,fps_scale:scale,frames})
    }
    pub fn frame_count(&self)->usize{self.frames.len()}
    pub fn decoded_bytes(&self)->usize{self.frames.iter().map(Vec::len).sum()}
    pub fn fps(&self)->f64{self.fps_rate as f64/self.fps_scale as f64}
    pub fn rgb_frame(&self,i:usize,deinterlace:bool)->Result<Vec<u8>,String>{
        let mut data=self.frames.get(i).ok_or("AVI frame index out of bounds")?.clone();
        if deinterlace{filter_y_rgb24(&mut data,self.width as usize,self.height as usize)?;}
        Ok(data)
    }
}
/// Blender's byte vertical fallback for RGB color mode on BGR24 AVI:
/// its four-byte ImBuf path deliberately skips the first channel unless the
/// color mode is RGBA. RGB's red byte remains unchanged; green/blue use the
/// vertical replicated-boundary filter with integer rounding residue.
/// This is the observed pinned Blender behavior, not general RGBA decoding.
pub fn filter_y_rgb24(data:&mut [u8],width:usize,height:usize)->Result<(),String>{
    let row=width.checked_mul(3).ok_or("Filter row overflow")?;
    if width==0||height==0||row.checked_mul(height)!=Some(data.len()){return Err("Invalid packed RGB buffer".into())}
    if height==1{return Ok(())}
    for x in 0..row{
        if x%3==0{continue}
        let mut prev=data[x] as u32;let mut cur=prev;let mut residue=2u32;
        for y in 0..height-1{
            let next=data[(y+1)*row+x] as u32;
            let sum=prev+2*cur+next+residue;data[y*row+x]=(sum>>2) as u8;residue=sum&3;
            prev=cur;cur=next;
        }
        let sum=prev+3*cur+residue;
        data[(height-1)*row+x]=(sum>>2) as u8;
    }
    Ok(())
}


#[cfg(test)]
mod tests{
    use super::*;
    fn chunk(tag:&[u8;4],b:&[u8])->Vec<u8>{
        let mut out=tag.to_vec();out.extend((b.len() as u32).to_le_bytes());out.extend(b);if b.len()%2==1{out.push(0);}out
    }
    fn list(tag:&[u8;4],children:&[Vec<u8>])->Vec<u8>{
        let mut data=tag.to_vec();for c in children{data.extend(c);}chunk(b"LIST",&data)
    }
    fn put32(b:&mut [u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_le_bytes());}
    fn put16(b:&mut [u8],i:usize,v:u16){b[i..i+2].copy_from_slice(&v.to_le_bytes());}
    fn fixture()->Vec<u8>{
        let (w,h,n)=(5u32,3u32,2u32);let stride=16usize;let size=stride*h as usize;
        let mut avih=vec![0;56];put32(&mut avih,0,40_000);put32(&mut avih,16,n);put32(&mut avih,24,1);put32(&mut avih,32,w);put32(&mut avih,36,h);
        let mut strh=vec![0;56];strh[..4].copy_from_slice(b"vids");strh[4..8].copy_from_slice(b"DIB ");
        put32(&mut strh,20,1);put32(&mut strh,24,25);put32(&mut strh,32,n);put32(&mut strh,36,size as u32);
        let mut strf=vec![0;40];put32(&mut strf,0,40);put32(&mut strf,4,w);put32(&mut strf,8,h);put16(&mut strf,12,1);put16(&mut strf,14,24);put32(&mut strf,20,size as u32);
        let mut frame=vec![0u8;size];
        for y in 0..h as usize{for x in 0..w as usize{
            let i=y*stride+x*3;frame[i..i+3].copy_from_slice(&[y as u8,x as u8,17]);
        }frame[y*stride+15]=0xFA;}
        let mut body=b"AVI ".to_vec();
        body.extend(list(b"hdrl",&[chunk(b"avih",&avih),list(b"strl",&[chunk(b"strh",&strh),chunk(b"strf",&strf)])]));
        body.extend(list(b"movi",&[chunk(b"00db",&frame),chunk(b"00db",&frame)]));
        chunk(b"RIFF",&body)
    }
    #[test]
    fn padded_raw_bottom_up_video_decodes_and_readback_is_immutable(){
        let m=AviMovie::decode(&fixture()).unwrap();
        assert_eq!((m.width,m.height,m.fps(),m.frame_count()),(5,3,25.0,2));
        let f=m.rgb_frame(0,false).unwrap();assert_eq!(f.len(),45);assert_eq!(&f[..6],&[17,0,0,17,1,0]);
        assert_eq!(&f[15..18],&[17,0,1]);assert_eq!(&f[42..],&[17,4,2]);
        assert_eq!(m.decoded_bytes(),90);assert!(m.rgb_frame(2,false).is_err());
        let a=m.rgb_frame(1,true).unwrap();assert_eq!(a,m.rgb_frame(1,true).unwrap());
        assert_eq!(f,m.rgb_frame(0,false).unwrap());
    }
    #[test]
    fn exact_byte_filter_feedback_and_strict_bad_headers(){
        let mut data=vec![0,0,0,255,255,255,0,0,0,255,255,255];
        filter_y_rgb24(&mut data,1,4).unwrap();
        assert_eq!(data,vec![0,64,64,255,127,127,0,128,128,255,191,191]);
        assert!(filter_y_rgb24(&mut [0u8;16],1,4).is_err()); // RGBA not supported by this RGB-only path
        let valid=fixture();
        assert!(AviMovie::decode(&valid[..valid.len()-1]).is_err());
        let mut b=valid.clone();
        let pos=b.windows(4).position(|v|v==b"strf").unwrap();b[pos+8+14]=32;
        assert!(AviMovie::decode(&b).is_err());
        let mut b=valid.clone();let pos=b.windows(4).position(|v|v==b"avih").unwrap();put32(&mut b,pos+8+24,2);
        assert!(AviMovie::decode(&b).is_err());
        let mut b=valid.clone();let pos=b.windows(4).position(|v|v==b"00db").unwrap();b[pos..pos+4].copy_from_slice(b"01wb");
        assert!(AviMovie::decode(&b).is_err());
        assert!(filter_y_rgb24(&mut [0u8;8],2,2).is_err());
    }
}

use super::*;
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Image16 {pub width:u32,pub height:u32,pub has_alpha:bool,pub rgba:Vec<u16>}
fn passes(w:usize,h:usize,adam:bool)->impl Iterator<Item=(usize,usize,usize,usize,usize,usize)>{
 let p:&[(usize,usize,usize,usize)]=if adam{&[(0,0,8,8),(4,0,8,8),(0,4,4,8),(2,0,4,4),(0,2,2,4),(1,0,2,2),(0,1,1,2)]}else{&[(0,0,1,1)]};
 p.iter().copied().filter(move |&(x,y,_,_)|x<w && y<h).map(move |(x,y,dx,dy)|(x,y,dx,dy,(w-x).div_ceil(dx),(h-y).div_ceil(dy)))
}
fn prediction(f:u8,row:&[u8],prev:&[u8],i:usize,bpp:usize)->u8{
 let a=if i>=bpp{row[i-bpp]}else{0};
 let b=prev[i];
 let c=if i>=bpp{prev[i-bpp]}else{0};
 match f{0=>0,1=>a,2=>b,3=>((a as u16+b as u16)/2) as u8,_=>paeth(a,b,c)}
}
pub fn encode_png(img:&Image8)->Result<Vec<u8>,AetherError>{
 validate_img8(img)?;
 encode(img.width,img.height,img.has_alpha,8,false,|i|img.rgba[i] as u16)
}
pub fn encode_png16(img:&Image16,adam7:bool)->Result<Vec<u8>,AetherError>{
 if checked_pixel_count(img.width,img.height)?*4!=img.rgba.len(){return Err(AetherError::InvalidInput("Invalid RGBA16 length".into()));}
 encode(img.width,img.height,img.has_alpha,16,adam7,|i|img.rgba[i])
}
fn encode(width:u32,height:u32,alpha:bool,depth:u8,adam:bool,sample:impl Fn(usize)->u16)->Result<Vec<u8>,AetherError>{
 let w=width as usize;let h=height as usize;
 let channels=if alpha{4}else{3};
 let bpp=channels*(depth as usize/8);
 let len:usize=passes(w,h,adam).map(|(_,_,_,_,nx,ny)|(nx*bpp+1)*ny).sum();
 if len>MAX_PNG_DECOMPRESSED{return Err(AetherError::InvalidInput("PNG exceeds limit".into()));}
 let mut raw=Vec::with_capacity(len);
 for (x,y,dx,dy,nx,_) in passes(w,h,adam){
 let mut prev=vec![0;nx*bpp];
 let mut row=Vec::with_capacity(nx*bpp);
 for yy in (y..h).step_by(dy){
 row.clear();
 for xx in (x..w).step_by(dx){
 for k in 0..channels{
 let v=sample((yy*w+xx)*4+k);
 if depth==16 {row.push((v>>8) as u8);}
 row.push(v as u8);
 }
 }
 let residual=|f,i:usize|row[i].wrapping_sub(prediction(f,&row,&prev,i,bpp));
 let best=(0..=4).min_by_key(|&f|(0..row.len()).map(|i|(residual(f,i) as i8).unsigned_abs() as usize).sum::<usize>()).unwrap();
 raw.push(best);
 raw.extend((0..row.len()).map(|i|residual(best,i)));
 std::mem::swap(&mut row,&mut prev);
 }
 }
 let mut out=PNG_SIGNATURE.to_vec();
 let mut header=width.to_be_bytes().to_vec();
 header.extend(height.to_be_bytes());
 header.extend([depth,if alpha{6}else{2},0,0,adam as u8]);
 png_push_chunk(&mut out,b"IHDR",&header);
 png_push_chunk(&mut out,b"IDAT",&crate::zlib_compress_fixed_lz77(&raw));
 png_push_chunk(&mut out,b"IEND",&[]);
 Ok(out)
}
pub fn decode_png(bytes:&[u8])->Result<Image8,AetherError>{
 let i=decode_png16(bytes)?;
 Ok(Image8{width:i.width,height:i.height,has_alpha:i.has_alpha,rgba:i.rgba.into_iter().map(|v|((v as u32+128)/257) as u8).collect()})
}
pub fn decode_png16(bytes:&[u8])->Result<Image16,AetherError>{
    if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
        return Err(AetherError::ParseError("invalid PNG signature".into()));
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut bit_depth=8;
    let mut interlace=0;
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    let mut idat = Vec::<u8>::new();
    let mut plte = Vec::<[u8; 3]>::new();
    let mut trns_alpha = Vec::<u8>::new();
    let mut trns_gray: Option<u16> = None;
    let mut trns_rgb: Option<[u16; 3]> = None;

    while pos < bytes.len() {
        let len_end = pos
            .checked_add(8)
            .ok_or_else(|| AetherError::ParseError("PNG chunk offset overflow".into()))?;
        if len_end > bytes.len() {
            return Err(AetherError::ParseError("truncated PNG chunk header".into()));
        }
        let clen = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let ctype: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
        let data_start = len_end;
        let data_end = data_start
            .checked_add(clen)
            .ok_or_else(|| AetherError::ParseError("PNG chunk length overflow".into()))?;
        let crc_end = data_end
            .checked_add(4)
            .ok_or_else(|| AetherError::ParseError("PNG CRC offset overflow".into()))?;
        if crc_end > bytes.len() {
            return Err(AetherError::ParseError("truncated PNG chunk body".into()));
        }
        let stored_crc = u32::from_be_bytes(bytes[data_end..crc_end].try_into().unwrap());
        let calc_crc = crc32(&bytes[pos + 4..data_end]);
        if stored_crc != calc_crc {
            return Err(AetherError::ParseError(format!(
                "PNG CRC32 mismatch in chunk {}",
                String::from_utf8_lossy(&ctype)
            )));
        }
        let payload = &bytes[data_start..data_end];
        pos = crc_end;

        match &ctype {
            b"IHDR" => {
                if saw_ihdr || clen != 13 {
                    return Err(AetherError::ParseError("invalid or duplicate PNG IHDR".into()));
                }
                width = u32::from_be_bytes(payload[0..4].try_into().unwrap());
                height = u32::from_be_bytes(payload[4..8].try_into().unwrap());
                bit_depth = payload[8];
                color_type = payload[9];
                let comp = payload[10];
                let filt = payload[11];
                interlace = payload[12];
                let depth_ok = match color_type {
                    0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
                    2 | 4 | 6 => matches!(bit_depth, 8 | 16),
                    3 => matches!(bit_depth, 1 | 2 | 4 | 8),
                    _ => matches!(bit_depth, 8 | 16),
                };
                if !depth_ok {
                    return Err(AetherError::ParseError(format!("unsupported PNG bit depth {bit_depth}")));
                }
                if !matches!(color_type, 0 | 2 | 3 | 4 | 6) {
                    return Err(AetherError::ParseError(format!("unsupported PNG color type {color_type}")));
                }
                if comp != 0 || filt != 0 || interlace > 1 {
                    return Err(AetherError::ParseError("unsupported PNG compression/filter/interlace".into()));
                }
                let _ = checked_pixel_count(width, height)?;
                saw_ihdr = true;
            }
            b"PLTE" => {
                if !saw_ihdr || clen == 0 || clen % 3 != 0 || clen > 256 * 3 {
                    return Err(AetherError::ParseError("invalid PNG PLTE chunk".into()));
                }
                plte.clear();
                for rgb in payload.chunks_exact(3) {
                    plte.push([rgb[0], rgb[1], rgb[2]]);
                }
            }
            b"tRNS" => match color_type {
                0 if clen == 2 => trns_gray = Some(u16::from_be_bytes([payload[0], payload[1]])),
                2 if clen == 6 => {
                    trns_rgb = Some([
                        u16::from_be_bytes([payload[0], payload[1]]),
                        u16::from_be_bytes([payload[2], payload[3]]),
                        u16::from_be_bytes([payload[4], payload[5]]),
                    ]);
                }
                3 if clen <= 256 => trns_alpha = payload.to_vec(),
                _ => return Err(AetherError::ParseError("invalid PNG tRNS chunk".into())),
            },
            b"IDAT" => {
                if !saw_ihdr {
                    return Err(AetherError::ParseError("PNG IDAT before IHDR".into()));
                }
                if idat.len().checked_add(clen).is_none_or(|l| l > MAX_PNG_DECOMPRESSED) {
                    return Err(AetherError::ParseError("PNG IDAT exceeds limit".into()));
                }
                idat.extend_from_slice(payload);
            }
            b"IEND" => {
                if clen != 0 {
                    return Err(AetherError::ParseError("non-empty PNG IEND chunk".into()));
                }
                saw_iend = true;
                break;
            }
            _ => {
                // Ignore ancillary chunks after validating their CRC32.
                if (ctype[0] & 0x20) == 0 {
                    return Err(AetherError::ParseError(format!(
                        "unsupported critical PNG chunk {}",
                        String::from_utf8_lossy(&ctype)
                    )));
                }
            }
        }
    }
    if !saw_ihdr || !saw_iend || idat.is_empty() {
        return Err(AetherError::ParseError("incomplete PNG stream".into()));
    }
    let n = checked_pixel_count(width, height)?;
    let w = width as usize;
    let h = height as usize;
    let channels = match color_type {
        0 | 3 => 1usize,
        4 => 2usize,
        2 => 3usize,
        6 => 4usize,
        _ => unreachable!(),
    };
    if color_type == 3 && plte.is_empty() {
        return Err(AetherError::ParseError("indexed PNG missing PLTE".into()));
    }

 let sample_bits=channels*bit_depth as usize;
 let bpp=sample_bits.div_ceil(8).max(1);
 let row_bytes=|nx:usize|(nx*sample_bits).div_ceil(8);
 let expected:usize=passes(w,h,interlace==1).map(|(_,_,_,_,nx,ny)|(row_bytes(nx)+1)*ny).sum();
 if expected>MAX_PNG_DECOMPRESSED{return Err(AetherError::ParseError("PNG exceeds limit".into()));}
 let raw=crate::zlib_decompress(&idat,expected)?;
 if raw.len()!=expected{return Err(AetherError::ParseError("PNG decoded length mismatch".into()));}
 let mut rgba=vec![65535;n*4];
 let has_alpha=matches!(color_type,4|6)|| !trns_alpha.is_empty() || trns_gray.is_some() || trns_rgb.is_some();
 let mut cursor=0;
 for (x,y,dx,dy,nx,_) in passes(w,h,interlace==1){
 let mut prev=vec![0;row_bytes(nx)];
 let mut row=prev.clone();
 for yy in (y..h).step_by(dy){
 let f=raw[cursor];cursor+=1;
 if f>4{return Err(AetherError::ParseError("Invalid PNG filter".into()));}
 for i in 0..row.len(){row[i]=raw[cursor+i].wrapping_add(prediction(f,&row,&prev,i,bpp));}
 cursor+=row.len();
 for (px,xx) in (x..w).step_by(dx).enumerate(){
 let read=|k:usize|{
    let sample=px*channels+k;
    if bit_depth==8 {row[sample] as u16}
    else if bit_depth==16{let i=sample*2;u16::from_be_bytes([row[i],row[i+1]])}
    else{let depth=bit_depth as usize;let bit=sample*depth;let shift=8-depth-(bit%8);((row[bit/8] as u16)>>shift)&((1u16<<depth)-1)}
 };
 let scale=|v:u16|((v as u32*65535)/((1u32<<bit_depth)-1)) as u16;
 let at=(yy*w+xx)*4;
 let dst=&mut rgba[at..at+4];
 match color_type{
 0|4=>{let v=read(0);dst[..3].fill(scale(v));if color_type==4{dst[3]=scale(read(1));}else if trns_gray==Some(v){dst[3]=0;}},
 2|6=>{let v=[read(0),read(1),read(2)];dst[..3].copy_from_slice(&v.map(scale));if color_type==6{dst[3]=scale(read(3));}else if trns_rgb==Some(v){dst[3]=0;}},
 3=>{let i=read(0) as usize;let rgb=plte.get(i).ok_or_else(||AetherError::ParseError("PNG palette index OOB".into()))?;dst[..3].copy_from_slice(&rgb.map(|v|v as u16*257));dst[3]=trns_alpha.get(i).copied().unwrap_or(255) as u16*257;},
 _=>unreachable!()
 }
 }
 std::mem::swap(&mut row,&mut prev);
 }
 }
 Ok(Image16{width,height,has_alpha,rgba})
}
#[test]
fn png_packed_depths_exact(){
    fn make_png(depth:u8,color_type:u8,w:u32,h:u32,adam:bool,raw:&[u8],plte:Option<&[u8]>,trns:Option<&[u8]>)->Vec<u8>{
        let mut png=PNG_SIGNATURE.to_vec();
        let mut ihdr=w.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[depth,color_type,0,0,adam as u8]);
        png_push_chunk(&mut png,b"IHDR",&ihdr);
        if let Some(data)=plte{png_push_chunk(&mut png,b"PLTE",data);}
        if let Some(data)=trns{png_push_chunk(&mut png,b"tRNS",data);}
        png_push_chunk(&mut png,b"IDAT",&crate::zlib_compress_fixed_lz77(raw));
        png_push_chunk(&mut png,b"IEND",&[]);
        png
    }
    let png=make_png(1,0,5,2,false,&[0,0xAF,2,0xA8],None,None); // second row UP: 0xAF+0xA8=0x57
    let samples=[65535,0,65535,0,65535,0,65535,0,65535,0];
    let mut expected=Vec::new();
    for v in samples{expected.extend_from_slice(&[v,v,v,65535]);}
    let image=decode_png16(&png).unwrap();
    assert_eq!((image.width,image.height),(5,2));
    assert_eq!(image.rgba,expected);

    let png=make_png(4,0,5,2,false,&[0,0x01,0x23,0x4F,0,0xFE,0xDC,0xBF],None,Some(&[0,2]));
    let samples=[0,1,2,3,4,15,14,13,12,11];
    let mut expected=Vec::new();
    for v in samples{let g=v*4369;expected.extend_from_slice(&[g,g,g,if v==2 {0}else{65535}]);}
    assert_eq!(decode_png16(&png).unwrap().rgba,expected);

    let palette=[255,0,0,0,255,0,0,0,255,255,255,255];
    let png=make_png(2,3,5,2,false,&[0,0x1B,0x3F,0,0xE4,0xFF],Some(&palette),Some(&[0,128,255]));
    let indices=[0,1,2,3,0,3,2,1,0,3];
    let colors=[[65535,0,0],[0,65535,0],[0,0,65535],[65535,65535,65535]];
    let alphas:[u16;4]=[0,128*257,65535,65535];
    let mut expected=Vec::new();
    for i in indices{let c=colors[i as usize];expected.extend_from_slice(&[c[0],c[1],c[2],alphas[i as usize]]);}
    assert_eq!(decode_png16(&png).unwrap().rgba,expected);
    // Pack the same fixture in independent Adam7 passes, preserving pad bits.
    let mut raw=Vec::new();
    for (x,y,dx,dy,nx,_) in passes(5,2,true){
        for yy in (y..2).step_by(dy){
            raw.push(0);
            let mut row=vec![0u8;(nx*2).div_ceil(8)];
            for (px,xx) in (x..5).step_by(dx).enumerate(){row[px/4]|=(indices[yy*5+xx] as u8)<<(6-(px%4)*2);}
            raw.extend(row);
        }
    }
    let adam=make_png(2,3,5,2,true,&raw,Some(&palette),Some(&[0,128,255]));
    assert_eq!(decode_png16(&adam).unwrap().rgba,expected);
}
#[test]
fn png16_adam7_exact(){
 for (w,h) in [(1,1),(2,7),(9,17),(25,1)]{
 for adam in [false,true]{
 let img=Image16{width:w,height:h,has_alpha:true,rgba:(0..w*h*4).map(|n|(n*12347) as u16).collect()};
 assert_eq!(decode_png16(&encode_png16(&img,adam).unwrap()).unwrap(),img);
 }
 }
}

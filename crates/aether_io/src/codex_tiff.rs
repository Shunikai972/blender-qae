//! Classic TIFF stripped raster. Integer 8-bit, chunky, top-left.
use super::*;

fn invalid()->AetherError {
    AetherError::ParseError("Invalid or unsupported TIFF raster".into())
}

/// MSB-first TIFF LZW. The dictionary changes width one code earlier than GIF.
fn un_lzw(data:&[u8], limit:usize)->Result<Vec<u8>,AetherError> {
    let mut out=Vec::with_capacity(limit);
    let mut bit=0;
    let mut width=9;
    let mut dictionary:Vec<Vec<u8>>=(0..258).map(|k|vec![k as u8]).collect();
    let mut previous:Option<usize>=None;
    loop {
        let mut code=0;
        for _ in 0..width {
            let b=*data.get(bit/8).ok_or_else(invalid)?;
            code=(code<<1)|((b>>(7-bit%8))&1) as usize;
            bit+=1;
        }
        match code {
            256=>{dictionary.truncate(258);width=9;previous=None;continue;}
            257=>break,
            _=>{}
        }
        if code>dictionary.len(){return Err(invalid());}
        if let Some(last)=previous {
            if dictionary.len()<4096 {
                let mut entry=dictionary[last].clone();
                entry.push(if code==dictionary.len(){entry[0]}else{dictionary[code][0]});
                dictionary.push(entry);
                if width<12 && dictionary.len()==(1<<width)-1 {width+=1;}
            }
        }
        let current=dictionary.get(code).ok_or_else(invalid)?;
        if out.len()+current.len()>limit {return Err(invalid());}
        out.extend(current);
        previous=Some(code);
    }
    Ok(out)
}

fn un_packbits(data:&[u8],expected:usize)->Result<Vec<u8>,AetherError>{
    let mut out=Vec::new();
    let mut pos=0usize;
    while pos<data.len(){
        let n=data[pos] as i8;
        pos=pos.checked_add(1).ok_or_else(||invalid())?;
        match n{
            0..=127=>{
                let count=n as usize+1;
                let end=pos.checked_add(count).ok_or_else(||invalid())?;
                if end>data.len(){return Err(invalid());}
                let new_len=out.len().checked_add(count).ok_or_else(||invalid())?;
                if new_len>expected{return Err(invalid());}
                out.extend_from_slice(&data[pos..end]);
                pos=end;
            }
            -127..=-1=>{
                let count=(1i16-n as i16) as usize;
                let byte=*data.get(pos).ok_or_else(||invalid())?;
                let new_len=out.len().checked_add(count).ok_or_else(||invalid())?;
                if new_len>expected{return Err(invalid());}
                out.resize(new_len,byte);
                pos=pos.checked_add(1).ok_or_else(||invalid())?;
            }
            -128=>{}
        }
    }
    if out.len()!=expected{return Err(invalid());}
    Ok(out)
}

pub fn decode_tiff(data:&[u8])->Result<Image8,AetherError>{
    let little=match data.get(..2){Some(b"II")=>true,Some(b"MM")=>false,_=>return Err(invalid())};
    let short=|p:usize|->Option<usize>{
        let b=data.get(p..p+2)?.try_into().ok()?;
        Some((if little{u16::from_le_bytes(b)}else{u16::from_be_bytes(b)}) as usize)
    };
    let long=|p:usize|->Option<usize>{
        let b=data.get(p..p+4)?.try_into().ok()?;
        Some((if little{u32::from_le_bytes(b)}else{u32::from_be_bytes(b)}) as usize)
    };
    if short(2)!=Some(42){return Err(invalid());}
    let ifd=long(4).ok_or_else(invalid)?;
    let count=short(ifd).ok_or_else(invalid)?;
    let mut tags=std::collections::BTreeMap::new();
    for i in 0..count {
        let p=ifd+2+i*12;
        let key=short(p).ok_or_else(invalid)?;
        if !matches!(key,256|257|258|259|262|273|274|277|278|279|284|317|338|339){continue;}
        let size=match short(p+2){Some(3)=>2,Some(4)=>4,_=>return Err(invalid())};
        let n=long(p+4).ok_or_else(invalid)?;
        if n==0 || n>MAX_IMAGE_DIM as usize || tags.contains_key(&key){return Err(invalid());}
        let at=if n*size<=4 {p+8}else{long(p+8).ok_or_else(invalid)?};
        let mut values=Vec::with_capacity(n);
        for j in 0..n {
            let pos=at+j*size;
            values.push(if size==2{short(pos)}else{long(pos)}.ok_or_else(invalid)?);
        }
        tags.insert(key,values);
    }
    let val=|tag,fallback|tags.get(&tag).map_or(fallback,|v|v[0]);
    let w=val(256,0);
    let h=val(257,0);
    let pixels=checked_pixel_count(w as u32,h as u32)?;
    let channels=val(277,1);
    let photo=val(262,99);
    let rows=val(278,h).min(h);
    let predictor=val(317,1);
    if !matches!((photo,channels),(0|1,1)|(2,3|4)) || rows==0 || val(274,1)!=1 ||
        val(284,1)!=1 || !matches!(predictor,1|2) ||
        tags.get(&258).is_none_or(|v|v.iter().any(|&b|b!=8)) ||
        tags.get(&339).is_some_and(|v|v.iter().any(|&b|b!=1)) ||
        (channels==4 && val(338,2)!=2) {return Err(invalid());}
    let offsets=tags.get(&273).ok_or_else(invalid)?;
    let sizes=tags.get(&279).ok_or_else(invalid)?;
    if offsets.len()!=h.div_ceil(rows) || offsets.len()!=sizes.len(){return Err(invalid());}
    let mut rgba=Vec::with_capacity(pixels*4);
    for (i,(&start,&len)) in offsets.iter().zip(sizes).enumerate() {
        let src=data.get(start..start.checked_add(len).ok_or_else(invalid)?).ok_or_else(invalid)?;
        let expected=rows.min(h-i*rows)*w*channels;
        let mut decoded=match val(259,1) {
            1 if len==expected=>src.to_vec(),
            5=>un_lzw(src,expected)?,
            8|32946=>crate::zlib_decompress(src,expected)?,
            32773=>un_packbits(src,expected)?,
            _=>return Err(invalid())
        };
        if decoded.len()!=expected{return Err(invalid());}
        for row in decoded.chunks_exact_mut(w*channels) {
            if predictor==2 {
                for i in channels..row.len(){row[i]=row[i].wrapping_add(row[i-channels]);}
            }
            for px in row.chunks_exact(channels){
                if channels==1 {
                    let v=if photo==0{255-px[0]}else{px[0]};
                    rgba.extend([v,v,v,255]);
                }else{rgba.extend([px[0],px[1],px[2],px.get(3).copied().unwrap_or(255)]);}
            }
        }
    }
    Image8::new(w as u32,h as u32,channels==4,rgba)
}

/// Write a little-endian single-strip RGB(A) TIFF with optional Adobe Deflate.
pub fn encode_tiff(img:&Image8,deflate:bool)->Result<Vec<u8>,AetherError>{
    validate_img8(img)?;
    let channels=if img.has_alpha{4}else{3};
    let bytes:Vec<u8>=img.rgba.chunks_exact(4).flat_map(|p|p[..channels].iter().copied()).collect();
    let payload=if deflate{crate::zlib_compress_fixed_lz77(&bytes)}else{bytes};
    let entries=if img.has_alpha{11u16}else{10};
    let bits=8+2+entries as u32*12+4;
    let mut out=b"II*\x00\x08\x00\x00\x00".to_vec();
    out.extend(entries.to_le_bytes());
    let mut tag=|key:u16,kind:u16,n:u32,value:u32|{
        out.extend(key.to_le_bytes());out.extend(kind.to_le_bytes());
        out.extend(n.to_le_bytes());out.extend(value.to_le_bytes());
    };
    tag(256,4,1,img.width);
    tag(257,4,1,img.height);
    tag(258,3,channels as u32,bits);
    tag(259,3,1,if deflate{8}else{1});
    tag(262,3,1,2);
    tag(273,4,1,bits+2*channels as u32);
    tag(277,3,1,channels as u32);
    tag(278,4,1,img.height);
    tag(279,4,1,payload.len() as u32);
    tag(284,3,1,1);
    if img.has_alpha{tag(338,3,1,2);}
    out.extend([0;4]);
    for _ in 0..channels {out.extend([8,0]);}
    out.extend(payload);
    Ok(out)
}

#[test]
fn packbits_packets(){
    assert_eq!(un_packbits(&[2,b'a',b'b',b'c'],3).unwrap(),b"abc".to_vec());
    assert_eq!(un_packbits(&[0xff,b'x',0x80,0,b'y'],3).unwrap(),b"xxy".to_vec());
    assert!(un_packbits(&[2,b'a'],3).is_err());
    assert!(un_packbits(&[0xff,b'x'],1).is_err());
    assert!(un_packbits(&[0,b'a'],2).is_err());
    assert_eq!(un_packbits(&[0x81,7],128).unwrap(),vec![7;128]);
    assert!(un_packbits(&[0x81,7],127).is_err());
    // Actual TIFF route with PackBits tag + run/literal mixed and exact pixel output.
    let img=Image8::new(2,1,false,vec![10,10,10,255,1,2,3,255]).unwrap();
    let mut tiff=encode_tiff(&img,false).unwrap();
    let p=8+2+3*12+8; // compression tag is fourth IFD entry
    tiff[p..p+2].copy_from_slice(&32773u16.to_le_bytes());
    let p=8+2+8*12+8; // StripByteCounts is ninth IFD entry
    let payload=[0xfe,10,2,1,2,3];
    tiff[p..p+4].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    let len=tiff.len();tiff.truncate(len-6);tiff.extend(payload);
    assert_eq!(decode_tiff(&tiff).unwrap(),img);
}

#[test]
fn tiff_strips(){
    let img=Image8::new(2,1,true,vec![255,0,254,12,56,255,1,255]).unwrap();
    for zip in [false,true]{
        let bytes=encode_tiff(&img,zip).unwrap();
        assert_eq!(decode_tiff(&bytes).unwrap(),img);
        assert!(decode_tiff(&bytes[..bytes.len()-1]).is_err());
    }
    // Clear, A, B, AB, ABA (self-reference), end.
    assert_eq!(un_lzw(&[128,16,72,80,40,36,4],7).unwrap(),b"ABABABA");
}

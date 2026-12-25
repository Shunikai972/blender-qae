//! Bounded regular extended-header Blosc2 chunks. No dictionaries, lazy frames,
//! plugin arrays, instrumentation, or unknown format variants are accepted.
use aether_core::AetherError;
use std::io::Read;
fn bad()->AetherError{AetherError::ParseError("Unsupported or malformed Blosc2 extended chunk".into())}
fn word(b:&[u8],i:usize)->Result<u32,AetherError>{Ok(u32::from_le_bytes(b.get(i..i+4).ok_or_else(bad)?.try_into().unwrap()))}
fn unbit(src:&[u8],size:usize)->Vec<u8>{
    let groups=src.len()/size/8;
    let mut dst=src.to_vec();
    for byte in 0..size{for group in 0..groups{for bit in 0..8{
        let plane=src[(byte*8+bit)*groups+group];
        for i in 0..8{let p=(group*8+i)*size+byte;if bit==0{dst[p]=0;}dst[p]|=((plane>>i)&1)<<bit;}
    }}}dst
}
fn decode_stream(codec:u8,block:&[u8],size:usize)->Result<Vec<u8>,AetherError>{
    if block.len()==size{return Ok(block.to_vec())}
    match codec{
        0x20=>crate::usdc::lz4_decompress_block(block,size),
        0x60=>crate::zlib_decompress(block,size),
        0x80=>{let mut input=block;let dec=ruzstd::decoding::StreamingDecoder::new(&mut input).map_err(|_|bad())?;let mut v=vec![];dec.take(size as u64+1).read_to_end(&mut v).map_err(|_|bad())?;if !input.is_empty(){return Err(bad())}Ok(v)},
        _=>Err(bad())
    }
}
pub(super) fn decompress_extended(src:&[u8],max_out:usize)->Result<Vec<u8>,AetherError>{
    if src.len()<32||!matches!(src[0],3|4|5)||src[2]&5!=5||src[1]!=1{return Err(bad())}
    let flags=src[2];let ty=src[3] as usize;let n=word(src,4)? as usize;let block=(word(src,8)? as usize).min(n.max(1));let c=word(src,12)? as usize;
    if n>max_out.min(256<<20)||c!=src.len()||ty==0||block==0||(src[0]!=3&&src[30]!=0)||src[31]&0x8f!=0||(src[0]==3&&src[31]!=0){return Err(bad())}
    // No filters on memcpy or special whole-chunk encodings. Validate exact dimensions.
    let special=(src[31]>>4)&7;
    match special {
        0=>{},
        1=>{if src.len()!=32{return Err(bad())}return Ok(vec![0;n])},
        2=>{if src.len()!=32||n%ty!=0||!matches!(ty,4|8){return Err(bad())}let pat=if ty==4{f32::NAN.to_bits().to_le_bytes().to_vec()}else{f64::NAN.to_bits().to_le_bytes().to_vec()};return Ok(pat.repeat(n/ty))},
        3=>{let pat=&src[32..];if pat.is_empty()||n%pat.len()!=0||n<pat.len(){return Err(bad())}return Ok(pat.repeat(n/pat.len()))},
        _=>return Err(bad())
    }
    if flags&2!=0{if src.len()!=32+n{return Err(bad())}return Ok(src[32..].to_vec())}
    let codec=flags&0xe0;if !matches!(codec,0x20|0x60|0x80){return Err(bad())}
    // Alpha formats did not initialize slot 5. Only accept standard filters.
    let slots=if src[0]==3{5}else{6};let filters=&src[16..16+slots];
    if filters.iter().any(|&f|f>2)||src[24..24+slots].iter().any(|&f|f!=0)||(src[0]!=3&&src[23]!=0){return Err(bad())}
    let count=n.div_ceil(block);if count==0||count>1_048_576{return Err(bad())}
    let end=count.checked_mul(4).and_then(|v|v.checked_add(32)).ok_or_else(bad)?;
    let starts:Vec<_>=src.get(32..end).ok_or_else(bad)?.chunks_exact(4).map(|p|u32::from_le_bytes(p.try_into().unwrap()) as usize).collect();
    let mut order=starts.clone();order.sort_unstable();order.push(c);
    if order[0]!=end||order.windows(2).any(|p|p[0]>=p[1]){return Err(bad())}
    let mut out=Vec::with_capacity(n);
    for (i,&start) in starts.iter().enumerate(){
        let expected=(n-i*block).min(block);
        // The extended header's split flag is authoritative for complete blocks;
        // the trailing partial block always uses a single stream.
        let streams=if flags&0x10==0&&expected==block{ty}else{1};if expected%streams!=0{return Err(bad())}
        let size=expected/streams;let mut data=&src[start..order[order.binary_search(&start).map_err(|_|bad())?+1]];
        let mut raw=Vec::with_capacity(expected);
        for _ in 0..streams{
            let len=word(data,0)? as i32;data=&data[4..];
            if len==0{raw.resize(raw.len()+size,0);continue}
            if len<0{let token=*data.first().ok_or_else(bad)?;data=&data[1..];if token!=1||len< -255{return Err(bad())}raw.resize(raw.len()+size,(-len) as u8);continue}
            let len=len as usize;let buf=data.get(..len).ok_or_else(bad)?;data=&data[len..];let r=decode_stream(codec,buf,size)?;if r.len()!=size{return Err(bad())}raw.extend(r);
        }
        if !data.is_empty(){return Err(bad())}
        for &f in filters.iter().rev(){
            raw=match f{1=>super::unshuffle_bytes(&raw,ty),2 if src[0]==3=>super::unshuffle_bits(&raw,ty),2=>unbit(&raw,ty),_=>raw};
        }
        out.extend(raw);
    }
    if out.len()!=n{return Err(bad())}Ok(out)
}

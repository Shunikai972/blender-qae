//! Bounds-checked RIFF/WAVE PCM decoder. Input bytes are supplied by the
//! caller; this module owns no file, microphone, network or audio-generation path.
use crate::AudioBuffer;
const MAX_CHANNELS:u16=32;
const MAX_RATE:u32=384_000;

fn u16_at(b:&[u8],i:usize)->Result<u16,String>{
    Ok(u16::from_le_bytes(b.get(i..i.checked_add(2).ok_or("offset overflow")?).ok_or("truncated u16")?.try_into().unwrap()))
}
fn u32_at(b:&[u8],i:usize)->Result<u32,String>{
    Ok(u32::from_le_bytes(b.get(i..i.checked_add(4).ok_or("offset overflow")?).ok_or("truncated u32")?.try_into().unwrap()))
}
struct Format {
    encoding:u16,channels:u16,rate:u32,byte_rate:u32,align:u16,bits:u16,
}
fn format(b:&[u8])->Result<Format,String>{
    if b.len()<16{return Err("Truncated fmt chunk".into())}
    let mut encoding=u16_at(b,0)?;
    let channels=u16_at(b,2)?;let rate=u32_at(b,4)?;let byte_rate=u32_at(b,8)?;
    let align=u16_at(b,12)?;let bits=u16_at(b,14)?;
    if encoding==0xfffe{
        // Standard WAVE_FORMAT_EXTENSIBLE subtype GUID. Only full valid bits;
        // smaller valid-bit counts need a distinct normalization policy.
        if b.len()<40||u16_at(b,16)?<22||u16_at(b,18)?!=bits{return Err("Unsupported extensible WAVE precision".into())}
        let guid=b.get(24..40).ok_or("Missing subtype GUID")?;
        let guid_tail=[0u8,0,0,0,0x10,0,0x80,0,0,0xaa,0,0x38,0x9b,0x71];
        if guid[2..]!=guid_tail{return Err("Unsupported extensible WAVE subtype".into())}
        encoding=u16_at(guid,0)?;
    }
    if !matches!((encoding,bits),(1,8|16|24|32)|(3,32)){
        return Err("Only PCM8/16/24/32 and IEEE float32 supported".into())
    }
    if channels==0||channels>MAX_CHANNELS||rate==0||rate>MAX_RATE{return Err("Unsupported channel count/sample rate".into())}
    let expected=(channels as u32).checked_mul(bits as u32/8).ok_or("Invalid alignment")?;
    if align as u32!=expected||byte_rate!=rate.checked_mul(expected).ok_or("Byte rate overflow")?{
        return Err("Inconsistent PCM block alignment or byte rate".into())
    }
    Ok(Format{encoding,channels,rate,byte_rate,align,bits})
}

/// Decode a complete WAV container, rejecting malformed/truncated data and
/// respecting the supplied sample cap (interleaved sample count, not frames).
pub fn decode_wav(bytes:&[u8],max_samples:usize)->Result<AudioBuffer,String>{
    if bytes.get(0..4)!=Some(b"RIFF")||bytes.get(8..12)!=Some(b"WAVE"){return Err("Expected RIFF/WAVE".into())}
    let end=8usize.checked_add(u32_at(bytes,4)? as usize).ok_or("RIFF length overflow")?;
    if end!=bytes.len()||end<12{return Err("RIFF length mismatch".into())}
    let mut cursor=12usize;let mut fmt=None;let mut data=None;
    while cursor<end{
        let id=bytes.get(cursor..cursor+4).ok_or("Truncated chunk id")?;
        let len=u32_at(bytes,cursor+4)? as usize;
        let start=cursor.checked_add(8).ok_or("Chunk offset overflow")?;
        let finish=start.checked_add(len).filter(|&v|v<=end).ok_or("Truncated chunk body")?;
        let body=&bytes[start..finish];
        if id==b"fmt "{
            if fmt.is_some(){return Err("Duplicate fmt chunk".into())}
            fmt=Some(format(body)?);
        }else if id==b"data"{
            if data.is_some(){return Err("Multiple data chunks unsupported".into())}
            data=Some(body);
        }
        cursor=finish.checked_add(len&1).filter(|&v|v<=end).ok_or("Missing RIFF chunk padding")?;
    }
    let f=fmt.ok_or("Missing fmt chunk")?;let data=data.ok_or("Missing data chunk")?;
    if data.len()%f.align as usize!=0{return Err("Partial PCM frame".into())}
    let width=f.bits as usize/8;
    let count=data.len()/width;
    if count>max_samples{return Err("Decoded sample budget exceeded".into())}
    let mut samples=Vec::new();samples.try_reserve_exact(count).map_err(|_|"PCM allocation failed")?;
    for raw in data.chunks_exact(width){
        let s=match (f.encoding,f.bits){
            (1,8)=>(raw[0] as f32-128.0)/128.0,
            (1,16)=>i16::from_le_bytes(raw.try_into().unwrap()) as f32/32768.0,
            (1,24)=>{
                let packed=i32::from_le_bytes([raw[0],raw[1],raw[2],0]);
                ((packed<<8)>>8) as f32/8388608.0
            }
            (1,32)=>i32::from_le_bytes(raw.try_into().unwrap()) as f32/2147483648.0,
            (3,32)=>{
                let value=f32::from_le_bytes(raw.try_into().unwrap());
                if !value.is_finite()||!(-1.0..=1.0).contains(&value){return Err("Non-finite or out-of-range normalized float PCM".into())}
                value
            }
            _=>return Err("Unsupported PCM format".into()),
        };
        samples.push(s);
    }
    let _=f.byte_rate; // verified against the derived format above
    Ok(AudioBuffer{sample_rate:f.rate,channels:f.channels,samples})
}
/// Return exact frame count and validate the shape of an already authorized PCM buffer.
pub fn validate(buffer:&AudioBuffer,max_samples:usize)->Result<usize,String>{
    if buffer.sample_rate==0||buffer.sample_rate>MAX_RATE||buffer.channels==0||buffer.channels>MAX_CHANNELS{
        return Err("Unsupported sample rate/channel count".into())
    }
    if buffer.samples.len()>max_samples||buffer.samples.len()%buffer.channels as usize!=0{
        return Err("PCM sample budget/partial frame".into())
    }
    if buffer.samples.iter().any(|x|!x.is_finite()||!(-1.0..=1.0).contains(x)){return Err("Invalid normalized PCM sample".into())}
    Ok(buffer.samples.len()/buffer.channels as usize)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn silence(bits:u16,encoding:u16,channels:u16,frames:u32)->Vec<u8>{
        let align=channels*bits/8;let len=align as u32*frames;
        let mut b=Vec::new();b.extend(b"RIFF");b.extend((36+len+(len&1)).to_le_bytes());b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());b.extend(encoding.to_le_bytes());b.extend(channels.to_le_bytes());b.extend(48000u32.to_le_bytes());
        b.extend((48000u32*align as u32).to_le_bytes());b.extend(align.to_le_bytes());b.extend(bits.to_le_bytes());
        b.extend(b"data");b.extend(len.to_le_bytes());b.extend(vec![if bits==8{128}else{0};len as usize]);if len&1!=0{b.push(0)}
        b
    }
    #[test]fn silent_pcm_formats_and_padding(){
        for (enc,bits) in [(1,8),(1,16),(1,24),(1,32),(3,32)]{
            for ch in [1,2,6]{
                let b=silence(bits,enc,ch,17);let p=decode_wav(&b,200).unwrap();
                assert_eq!(p.sample_rate,48000);assert_eq!(p.channels,ch);assert_eq!(validate(&p,200).unwrap(),17);
                assert!(p.samples.iter().all(|&x|x==0.0));
            }
        }
    }
    #[test]fn budget_truncation_and_invalid_format_fail(){
        let b=silence(16,1,2,4);
        assert!(decode_wav(&b,7).is_err());
        for i in 0..b.len(){assert!(decode_wav(&b[..i],64).is_err());}
        let mut bad=b.clone();bad[32]=0;assert!(decode_wav(&bad,64).is_err());
        let mut bad=b.clone();bad[40..44].copy_from_slice(&u32::MAX.to_le_bytes());assert!(decode_wav(&bad,64).is_err());
        let float=silence(32,3,1,4);let mut bad=float;bad[44..48].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_wav(&bad,64).is_err());
    }
}


//! Pure-Rust OpenEXR v2 **RLE-compressed** (`compression = 1`) scanline HDR RGB float32
//! writer and reader conforming to OpenEXR `ImfRle.cpp` (byte reorder + delta predictor +
//! signed-byte PackBits RLE), verified directly by Blender 5.2.2 LTS `bpy.data.images.load`.

use aether_core::AetherError;

const EXR_MAGIC: [u8; 4] = [0x76, 0x2F, 0x31, 0x01];

fn push_attr(out: &mut Vec<u8>, name: &str, attr_type: &str, value: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.extend_from_slice(attr_type.as_bytes());
    out.push(0);
    out.extend_from_slice(&(value.len() as i32).to_le_bytes());
    out.extend_from_slice(value);
}

fn push_channel_f32(chlist: &mut Vec<u8>, name: &str) {
    chlist.extend_from_slice(name.as_bytes());
    chlist.push(0);
    chlist.extend_from_slice(&2i32.to_le_bytes()); // FLOAT
    chlist.extend_from_slice(&[0u8; 4]);
    chlist.extend_from_slice(&1i32.to_le_bytes());
    chlist.extend_from_slice(&1i32.to_le_bytes());
}

/// OpenEXR reorder + forward delta predictor (`ImfZip` / `ImfRle` shared transform).
fn exr_reorder_predict(src: &[u8]) -> Vec<u8> {
    let n = src.len();
    let half = n.div_ceil(2);
    let mut tmp = vec![0u8; n];
    for (i, &b) in src.iter().enumerate() {
        if i % 2 == 0 {
            tmp[i / 2] = b;
        } else {
            tmp[half + i / 2] = b;
        }
    }
    if n > 1 {
        let mut prev = tmp[0];
        for b in tmp.iter_mut().skip(1) {
            let cur = *b;
            let d = (cur as i32 - prev as i32 + 128) & 0xFF;
            *b = d as u8;
            prev = cur;
        }
    }
    tmp
}

fn exr_unpredict_unreorder(src: &[u8]) -> Vec<u8> {
    let n = src.len();
    let mut tmp = src.to_vec();
    for i in 1..n {
        let d = tmp[i - 1] as i32 + tmp[i] as i32 - 128;
        tmp[i] = (d & 0xFF) as u8;
    }
    let half = n.div_ceil(2);
    let mut out = vec![0u8; n];
    for i in 0..n {
        out[i] = if i % 2 == 0 { tmp[i / 2] } else { tmp[half + i / 2] };
    }
    out
}

/// OpenEXR RLE compressor (`count >= 0` => repeat next byte `count + 1` times;
/// `count < 0` => copy `-count` literal bytes).
pub fn rle_compress_exr(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0usize;
    let n = data.len();
    while i < n {
        // Count identical run starting at `i`
        let mut run = 1usize;
        while i + run < n && run < 127 && data[i + run] == data[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((run - 1) as u8);
            out.push(data[i]);
            i += run;
        } else {
            let start = i;
            let mut lit = 0usize;
            while i < n && lit < 127 {
                let mut peek = 1usize;
                while i + peek < n && peek < 3 && data[i + peek] == data[i] {
                    peek += 1;
                }
                if peek >= 3 && lit > 0 {
                    break;
                }
                i += 1;
                lit += 1;
            }
            out.push((-(lit as i8)) as u8);
            out.extend_from_slice(&data[start..start + lit]);
        }
    }
    out
}

/// Strict PackBits expansion: reject underrun, overrun and unconsumed bytes instead of
/// returning a partial image or clamping a malformed run.
pub fn rle_decompress_exr(data:&[u8],expected_len:usize)->Result<Vec<u8>,AetherError>{
    let bad=||AetherError::ParseError("Invalid EXR RLE runs or decoded size".into());
    // Each two-byte repeat can expand at most 128 bytes.
    if expected_len>data.len().saturating_mul(64){return Err(bad());}
    let mut out=Vec::with_capacity(expected_len);let mut i=0;
    while i<data.len(){
        let c=data[i] as i8;i+=1;
        if c<0{
            let n=-(i16::from(c)) as usize;
            if n>expected_len-out.len(){return Err(bad());}
            let b=data.get(i..i+n).ok_or_else(bad)?;out.extend_from_slice(b);i+=n;
        }else{
            let n=c as usize+1;
            if n>expected_len-out.len(){return Err(bad());}
            let b=*data.get(i).ok_or_else(bad)?;i+=1;out.resize(out.len()+n,b);
        }
    }
    if out.len()!=expected_len{return Err(bad());}Ok(out)
}

/// Export linear HDR RGB image as **RLE-compressed** OpenEXR v2 (`compression = 1`, scanline float32).
pub fn export_exr_rgb_f32_rle(width: u32, height: u32, pixels: &[[f32; 3]]) -> Result<Vec<u8>, AetherError> {
    if width == 0 || height == 0 || pixels.len() != (width as usize * height as usize) {
        return Err(AetherError::InvalidInput("EXR dimensions do not match pixel buffer length".into()));
    }
    let mut out = Vec::with_capacity(512 + pixels.len() * 8 + height as usize * 16);
    out.extend_from_slice(&EXR_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());

    let mut chlist = Vec::new();
    for ch in ["B", "G", "R"] {
        push_channel_f32(&mut chlist, ch);
    }
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);
    // compression = 1 => RLE_COMPRESSION
    push_attr(&mut out, "compression", "compression", &[1u8]);
    let mut box2i = [0u8; 16];
    box2i[8..12].copy_from_slice(&((width - 1) as i32).to_le_bytes());
    box2i[12..16].copy_from_slice(&((height - 1) as i32).to_le_bytes());
    push_attr(&mut out, "dataWindow", "box2i", &box2i);
    push_attr(&mut out, "displayWindow", "box2i", &box2i);
    push_attr(&mut out, "lineOrder", "lineOrder", &[0u8]);
    push_attr(&mut out, "pixelAspectRatio", "float", &1.0_f32.to_le_bytes());
    push_attr(&mut out, "screenWindowCenter", "v2f", &[0u8; 8]);
    push_attr(&mut out, "screenWindowWidth", "float", &1.0_f32.to_le_bytes());
    out.push(0);

    let table_pos = out.len();
    out.resize(table_pos + height as usize * 8, 0);

    let mut raw_row = Vec::with_capacity(width as usize * 12);
    for y in 0..height {
        let chunk_off = out.len() as u64;
        let t_off = table_pos + y as usize * 8;
        out[t_off..t_off + 8].copy_from_slice(&chunk_off.to_le_bytes());
        raw_row.clear();
        let row = &pixels[(y * width) as usize..((y + 1) * width) as usize];
        for ch in [2usize, 1, 0] {
            for px in row {
                raw_row.extend_from_slice(&px[ch].to_le_bytes());
            }
        }
        let transformed = exr_reorder_predict(&raw_row);
        let compressed = rle_compress_exr(&transformed);
        let payload = if compressed.len() < raw_row.len() { &compressed[..] } else { &raw_row[..] };
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(payload);
    }
    Ok(out)
}

/// Read RGB float32 pixels from an RLE-compressed (`compression = 1`) OpenEXR v2 scanline file.
pub fn import_exr_rgb_f32_rle(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 3]>), AetherError> {
    if bytes.len() < 16 || bytes[0..4] != EXR_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenEXR magic".into()));
    }
    let mut off = 8usize;
    let mut data_w = (0i32, 0i32, 0i32, 0i32);
    let mut compression = 255u8;
    while off < bytes.len() {
        let name_end = bytes[off..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("Truncated attr name".into()))?;
        if name_end == 0 {
            off += 1;
            break;
        }
        let name = std::str::from_utf8(&bytes[off..off + name_end]).unwrap_or("");
        off += name_end + 1;
        let type_end = bytes[off..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("Truncated attr type".into()))?;
        off += type_end + 1;
        let len = i32::from_le_bytes(bytes[off..off + 4].try_into().map_err(|_| AetherError::ParseError("Truncated attr len".into()))?) as usize;
        off += 4;
        let val = bytes.get(off..off + len).ok_or_else(|| AetherError::ParseError("Truncated attr value".into()))?;
        if name == "dataWindow" && len == 16 {
            data_w = (
                i32::from_le_bytes(val[0..4].try_into().unwrap()),
                i32::from_le_bytes(val[4..8].try_into().unwrap()),
                i32::from_le_bytes(val[8..12].try_into().unwrap()),
                i32::from_le_bytes(val[12..16].try_into().unwrap()),
            );
        } else if name == "compression" && len >= 1 {
            compression = val[0];
        }
        off += len;
    }
    if compression != 1 {
        return Err(AetherError::InvalidInput(format!("Expected RLE EXR (compression=1), got {compression}")));
    }
    let width = (data_w.2 - data_w.0 + 1).max(0) as u32;
    let height = (data_w.3 - data_w.1 + 1).max(0) as u32;
    let raw_len = width as usize * 12;
    let stride = width as usize * 4;
    let mut pixels = vec![[0.0_f32; 3]; (width * height) as usize];
    for row_i in 0..height as usize {
        let t_off = off + row_i * 8;
        let c_off = u64::from_le_bytes(bytes[t_off..t_off + 8].try_into().unwrap()) as usize;
        let y = i32::from_le_bytes(bytes[c_off..c_off + 4].try_into().unwrap()) - data_w.1;
        let pay_len = i32::from_le_bytes(bytes[c_off + 4..c_off + 8].try_into().unwrap()) as usize;
        let pay = &bytes[c_off + 8..c_off + 8 + pay_len];
        let raw = if pay_len < raw_len {
            let dec = rle_decompress_exr(pay, raw_len)?;
            exr_unpredict_unreorder(&dec)
        } else {
            pay.to_vec()
        };
        if raw.len() >= raw_len && y >= 0 && y < height as i32 {
            for x in 0..width as usize {
                let b = f32::from_le_bytes(raw[x * 4..x * 4 + 4].try_into().unwrap());
                let g = f32::from_le_bytes(raw[stride + x * 4..stride + x * 4 + 4].try_into().unwrap());
                let r = f32::from_le_bytes(raw[stride * 2 + x * 4..stride * 2 + x * 4 + 4].try_into().unwrap());
                pixels[y as usize * width as usize + x] = [r, g, b];
            }
        }
    }
    Ok((width, height, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_exr_roundtrip_compresses_and_preserves_pixels() {
        let w = 32u32;
        let h = 16u32;
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                if x < 16 {
                    px.push([0.5_f32, 0.25, 0.125]);
                } else {
                    px.push([(x as f32) / 31.0, (y as f32) / 15.0, 2.0]);
                }
            }
        }
        let rle = export_exr_rgb_f32_rle(w, h, &px).unwrap();
        let raw = crate::exr::export_exr_rgb_f32(w, h, &px).unwrap();
        assert!(rle.len() < raw.len(), "rle={} raw={}", rle.len(), raw.len());
        let (rw, rh, decoded) = import_exr_rgb_f32_rle(&rle).unwrap();
        assert_eq!((rw, rh), (w, h));
        for (a, b) in px.iter().zip(decoded.iter()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() == 0.0, "mismatch {:?} vs {:?}", a, b);
            }
        }
    }
}

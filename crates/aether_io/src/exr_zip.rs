//! Pure-Rust RFC 1950/1951 **zlib DEFLATE Fixed-Huffman + LZ77** compressor and
//! **OpenEXR v2 ZIP (`compression = 3`, 16-scanline blocks)** HDR RGB float32 writer,
//! conforming to `ImfZip.cpp` (byte reorder + delta predictor + zlib), verified directly
//! by Blender 5.2.2 LTS `bpy.data.images.load`.

use aether_core::AetherError;

const EXR_MAGIC: [u8; 4] = [0x76, 0x2F, 0x31, 0x01];
const EXR_ZIP_COMPRESSION: u8 = 3;
const ZIP_LINES_PER_BLOCK: u32 = 16;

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

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

struct BitWriter {
    bytes: Vec<u8>,
    cur: u8,
    nbits: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self { bytes: Vec::with_capacity(cap), cur: 0, nbits: 0 }
    }
    /// Write `len` bits LSB-first (DEFLATE header & extra bits).
    fn write_lsb(&mut self, val: u32, len: u8) {
        for i in 0..len {
            let bit = ((val >> i) & 1) as u8;
            self.cur |= bit << self.nbits;
            self.nbits += 1;
            if self.nbits == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.nbits = 0;
            }
        }
    }
    /// Write `len` bits MSB-first (DEFLATE Huffman codes).
    fn write_msb(&mut self, code: u32, len: u8) {
        for i in (0..len).rev() {
            let bit = ((code >> i) & 1) as u8;
            self.cur |= bit << self.nbits;
            self.nbits += 1;
            if self.nbits == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.nbits = 0;
            }
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.bytes.push(self.cur);
        }
        self.bytes
    }
}

fn emit_fixed_lit(bw: &mut BitWriter, sym: u16) {
    if sym <= 143 {
        bw.write_msb(0x30 + sym as u32, 8);
    } else if sym <= 255 {
        bw.write_msb(0x190 + (sym as u32 - 144), 9);
    } else if sym <= 279 {
        bw.write_msb(sym as u32 - 256, 7);
    } else {
        bw.write_msb(0xC0 + (sym as u32 - 280), 8);
    }
}

const LEN_BASES: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31,
    35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
    3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASES: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193,
    257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
    7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

/// Pure-Rust RFC 1950/1951 zlib LZ77 + Fixed-Huffman compressor (`BTYPE = 01`).
pub fn zlib_compress_fixed_lz77(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(data.len().max(16));
    bw.write_lsb(1, 1); // BFINAL = 1
    bw.write_lsb(1, 2); // BTYPE = 01 (fixed Huffman)

    let n = data.len();
    // Lightweight hash chain (3-byte key -> last seen position) for fast pure-Rust LZ77.
    let mut head = vec![usize::MAX; 4096];
    let mut pos = 0usize;
    while pos < n {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if pos + 3 <= n {
            let h = (((data[pos] as usize) << 8) ^ ((data[pos + 1] as usize) << 4) ^ (data[pos + 2] as usize)) & 4095;
            let cand = head[h];
            head[h] = pos;
            if cand != usize::MAX && pos > cand && pos - cand <= 32768 {
                let mut m = 0usize;
                let lim = (n - pos).min(258);
                while m < lim && data[cand + m] == data[pos + m] {
                    m += 1;
                }
                if m >= 3 {
                    best_len = m;
                    best_dist = pos - cand;
                }
            }
        }
        if best_len >= 3 {
            let mut l_idx = 28usize;
            for k in (0..LEN_BASES.len()).rev() {
                if best_len >= LEN_BASES[k] {
                    l_idx = k;
                    break;
                }
            }
            emit_fixed_lit(&mut bw, 257 + l_idx as u16);
            if LEN_EXTRA[l_idx] > 0 {
                bw.write_lsb((best_len - LEN_BASES[l_idx]) as u32, LEN_EXTRA[l_idx]);
            }
            let mut d_idx = 29usize;
            for k in (0..DIST_BASES.len()).rev() {
                if best_dist >= DIST_BASES[k] {
                    d_idx = k;
                    break;
                }
            }
            bw.write_msb(d_idx as u32, 5);
            if DIST_EXTRA[d_idx] > 0 {
                bw.write_lsb((best_dist - DIST_BASES[d_idx]) as u32, DIST_EXTRA[d_idx]);
            }
            pos += best_len;
        } else {
            emit_fixed_lit(&mut bw, data[pos] as u16);
            pos += 1;
        }
    }
    emit_fixed_lit(&mut bw, 256); // EOB

    let deflated = bw.finish();
    let mut out = Vec::with_capacity(2 + deflated.len() + 4);
    out.push(0x78); // CM=8 (DEFLATE), CINFO=7 (32K window)
    out.push(0x9C); // FCHECK valid (0x789C % 31 == 0), default level
    out.extend_from_slice(&deflated);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

#[test]
fn deflate_last_distance_and_length_codes() {
    for distance in [24576, 24577, 32768] {
        let mut marker = vec![255; 258];
        marker[..3].copy_from_slice(&[1, 2, 3]);
        let mut src = marker.clone();
        src.resize(distance, 0);
        src.extend(marker);
        let packed = zlib_compress_fixed_lz77(&src);
        assert_eq!(crate::zlib_decompress(&packed, src.len()).unwrap(), src);
    }
}

/// Export linear float32 RGB image to OpenEXR v2 ZIP-compressed (`compression = 3`, 16-scanline blocks).
pub fn export_exr_rgb_f32_zip(width: u32, height: u32, pixels_rgb: &[[f32; 3]]) -> Result<Vec<u8>, AetherError> {
    if width == 0 || height == 0 || pixels_rgb.len() != (width * height) as usize {
        return Err(AetherError::InvalidInput("EXR ZIP pixel buffer size mismatch".into()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&EXR_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());

    let mut chlist = Vec::new();
    push_channel_f32(&mut chlist, "B");
    push_channel_f32(&mut chlist, "G");
    push_channel_f32(&mut chlist, "R");
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);
    push_attr(&mut out, "compression", "compression", &[EXR_ZIP_COMPRESSION]);
    let mut box2i = Vec::with_capacity(16);
    for v in [0i32, 0, (width - 1) as i32, (height - 1) as i32] {
        box2i.extend_from_slice(&v.to_le_bytes());
    }
    push_attr(&mut out, "dataWindow", "box2i", &box2i);
    push_attr(&mut out, "displayWindow", "box2i", &box2i);
    push_attr(&mut out, "lineOrder", "lineOrder", &[0]);
    push_attr(&mut out, "pixelAspectRatio", "float", &1.0f32.to_le_bytes());
    push_attr(&mut out, "screenWindowCenter", "v2f", &[0u8; 8]);
    push_attr(&mut out, "screenWindowWidth", "float", &1.0f32.to_le_bytes());
    out.push(0);

    let num_chunks = height.div_ceil(ZIP_LINES_PER_BLOCK) as usize;
    let table_pos = out.len();
    out.resize(table_pos + num_chunks * 8, 0);

    let mut offsets = Vec::with_capacity(num_chunks);
    for chunk in 0..num_chunks {
        let y_start = (chunk as u32) * ZIP_LINES_PER_BLOCK;
        let y_end = (y_start + ZIP_LINES_PER_BLOCK).min(height);
        let mut raw = Vec::with_capacity(((y_end - y_start) * width * 12) as usize);
        for y in y_start..y_end {
            let row = (height - 1 - y) as usize; // top-to-bottom EXR convention
            let base = row * width as usize;
            for x in 0..width as usize {
                raw.extend_from_slice(&pixels_rgb[base + x][2].to_le_bytes());
            }
            for x in 0..width as usize {
                raw.extend_from_slice(&pixels_rgb[base + x][1].to_le_bytes());
            }
            for x in 0..width as usize {
                raw.extend_from_slice(&pixels_rgb[base + x][0].to_le_bytes());
            }
        }
        let predicted = exr_reorder_predict(&raw);
        let z = zlib_compress_fixed_lz77(&predicted);
        let payload = if z.len() < raw.len() { z } else { raw };
        offsets.push(out.len() as u64);
        out.extend_from_slice(&(y_start as i32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
    }
    for (i, off) in offsets.iter().enumerate() {
        out[table_pos + i * 8..table_pos + i * 8 + 8].copy_from_slice(&off.to_le_bytes());
    }
    Ok(out)
}

/// Export multi-layer AOV OpenEXR v2 (`beauty.{B,G,R}`, `depth.Z`, `normal.{X,Y,Z}`) compressed
/// with pure-Rust RFC 1950/1951 LZ77 + Fixed Huffman ZIP (`compression = 3`, 16-scanline blocks).
pub fn export_exr_multilayer_f32_zip(
    width: u32,
    height: u32,
    beauty_rgb: &[[f32; 3]],
    depth: &[f32],
    normals: &[[f32; 3]],
) -> Result<Vec<u8>, AetherError> {
    let total = (width * height) as usize;
    if width == 0 || height == 0 || beauty_rgb.len() != total || depth.len() != total || normals.len() != total {
        return Err(AetherError::InvalidInput("EXR multilayer ZIP buffer size mismatch".into()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&EXR_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());

    let mut chlist = Vec::new();
    for ch in ["beauty.B", "beauty.G", "beauty.R", "depth.Z", "normal.X", "normal.Y", "normal.Z"] {
        push_channel_f32(&mut chlist, ch);
    }
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);
    push_attr(&mut out, "compression", "compression", &[EXR_ZIP_COMPRESSION]);
    let mut box2i = Vec::with_capacity(16);
    for v in [0i32, 0, (width - 1) as i32, (height - 1) as i32] {
        box2i.extend_from_slice(&v.to_le_bytes());
    }
    push_attr(&mut out, "dataWindow", "box2i", &box2i);
    push_attr(&mut out, "displayWindow", "box2i", &box2i);
    push_attr(&mut out, "lineOrder", "lineOrder", &[0]);
    push_attr(&mut out, "pixelAspectRatio", "float", &1.0f32.to_le_bytes());
    push_attr(&mut out, "screenWindowCenter", "v2f", &[0u8; 8]);
    push_attr(&mut out, "screenWindowWidth", "float", &1.0f32.to_le_bytes());
    out.push(0);

    let num_chunks = height.div_ceil(ZIP_LINES_PER_BLOCK) as usize;
    let table_pos = out.len();
    out.resize(table_pos + num_chunks * 8, 0);

    let mut offsets = Vec::with_capacity(num_chunks);
    for chunk in 0..num_chunks {
        let y_start = (chunk as u32) * ZIP_LINES_PER_BLOCK;
        let y_end = (y_start + ZIP_LINES_PER_BLOCK).min(height);
        let mut raw = Vec::with_capacity(((y_end - y_start) * width * 28) as usize);
        for y in y_start..y_end {
            let row = (height - 1 - y) as usize;
            let base = row * width as usize;
            for x in 0..width as usize { raw.extend_from_slice(&beauty_rgb[base + x][2].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&beauty_rgb[base + x][1].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&beauty_rgb[base + x][0].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&depth[base + x].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&normals[base + x][0].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&normals[base + x][1].to_le_bytes()); }
            for x in 0..width as usize { raw.extend_from_slice(&normals[base + x][2].to_le_bytes()); }
        }
        let predicted = exr_reorder_predict(&raw);
        let z = zlib_compress_fixed_lz77(&predicted);
        let payload = if z.len() < raw.len() { z } else { raw };
        offsets.push(out.len() as u64);
        out.extend_from_slice(&(y_start as i32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
    }
    for (i, off) in offsets.iter().enumerate() {
        out[table_pos + i * 8..table_pos + i * 8 + 8].copy_from_slice(&off.to_le_bytes());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zlib_fixed_lz77_shrinks_repetitive_data() {
        let data = vec![0x42u8; 4096];
        let z = zlib_compress_fixed_lz77(&data);
        assert_eq!(z[0], 0x78);
        assert!(z.len() < data.len() / 8, "len={}", z.len());
    }

    #[test]
    fn exr_zip_compresses_smooth_hdr_gradient() {
        let (w, h) = (32u32, 32u32);
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                if x < 16 { px.push([0.5_f32, 0.25, 0.125]); }
                else { px.push([(x as f32) / 31.0, (y as f32) / 31.0, 2.0]); }
            }
        }
        let zip = export_exr_rgb_f32_zip(w, h, &px).unwrap();
        let raw = crate::export_exr_rgb_f32(w, h, &px).unwrap();
        assert!(zip.len() < raw.len(), "zip={} raw={}", zip.len(), raw.len());
        let (rw, rh, rpx) = import_exr_rgb_f32_zip(&zip).unwrap();
        assert_eq!((rw, rh), (w, h));
        assert_eq!(rpx[0], px[0]);
        assert_eq!(rpx[31], px[31]);
        assert_eq!(rpx[(w * h - 1) as usize], px[(w * h - 1) as usize]);
    }
}

pub(crate) fn exr_unpredict_unreorder(src: &[u8]) -> Vec<u8> {
    let n = src.len();
    let mut tmp = src.to_vec();
    for i in 1..n {
        let d = (tmp[i - 1] as i32) + (tmp[i] as i32) - 128;
        tmp[i] = (d & 0xFF) as u8;
    }
    let half = n.div_ceil(2);
    let mut out = vec![0u8; n];
    for i in 0..n {
        out[i] = if i % 2 == 0 { tmp[i / 2] } else { tmp[half + i / 2] };
    }
    out
}

/// Import a pure-Rust or Blender-exported OpenEXR v2 ZIP (`compression = 3`, 16-scanline blocks)
/// RGB float32 (`B`, `G`, `R` channels) image. Zero C/external crates, `#![forbid(unsafe_code)]`.
pub fn import_exr_rgb_f32_zip(data: &[u8]) -> Result<(u32, u32, Vec<[f32; 3]>), AetherError> {
    if data.len() < 16 || data[0..4] != EXR_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenEXR magic".into()));
    }
    let mut p = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut comp = 0u8;
    let mut ch_order: Vec<String> = Vec::new();
    while p < data.len() && data[p] != 0 {
        let ne = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR attr name EOF".into()))?;
        let name = String::from_utf8_lossy(&data[p..p + ne]).into_owned();
        p += ne + 1;
        let te = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR attr type EOF".into()))?;
        p += te + 1;
        if p + 4 > data.len() { return Err(AetherError::ParseError("EXR attr len EOF".into())); }
        let alen = i32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
        p += 4;
        if p + alen > data.len() { return Err(AetherError::ParseError("EXR attr val EOF".into())); }
        let val = &data[p..p + alen];
        if name == "dataWindow" && alen == 16 {
            let x0 = i32::from_le_bytes(val[0..4].try_into().unwrap());
            let y0 = i32::from_le_bytes(val[4..8].try_into().unwrap());
            let x1 = i32::from_le_bytes(val[8..12].try_into().unwrap());
            let y1 = i32::from_le_bytes(val[12..16].try_into().unwrap());
            w = (x1 - x0 + 1).max(0) as u32;
            h = (y1 - y0 + 1).max(0) as u32;
        } else if name == "compression" && alen >= 1 {
            comp = val[0];
        } else if name == "channels" {
            let mut cp = 0usize;
            while cp < val.len() && val[cp] != 0 {
                let ce = val[cp..].iter().position(|&b| b == 0).unwrap_or(0);
                ch_order.push(String::from_utf8_lossy(&val[cp..cp + ce]).into_owned());
                cp += ce + 1 + 16;
            }
        }
        p += alen;
    }
    if comp != EXR_ZIP_COMPRESSION {
        return Err(AetherError::ParseError(format!("Expected EXR ZIP compression=3, got {comp}")));
    }
    if w == 0 || h == 0 || ch_order.len() < 3 {
        return Err(AetherError::ParseError("EXR missing dimensions or RGB channels".into()));
    }
    p += 1; // trailing header null byte
    let nch = ch_order.len();
    let num_chunks = h.div_ceil(ZIP_LINES_PER_BLOCK) as usize;
    if p + num_chunks * 8 > data.len() {
        return Err(AetherError::ParseError("EXR offset table truncated".into()));
    }
    let mut pixels = vec![[0.0f32; 3]; (w * h) as usize];
    for ci in 0..num_chunks {
        let off = u64::from_le_bytes(data[p + ci * 8..p + ci * 8 + 8].try_into().unwrap()) as usize;
        if off + 8 > data.len() { return Err(AetherError::ParseError("EXR chunk header EOF".into())); }
        let y_start = i32::from_le_bytes(data[off..off + 4].try_into().unwrap()) as u32;
        let plen = i32::from_le_bytes(data[off + 4..off + 8].try_into().unwrap()) as usize;
        let lines = (ZIP_LINES_PER_BLOCK).min(h.saturating_sub(y_start));
        let expected = (lines as usize) * (w as usize) * nch * 4;
        if off + 8 + plen > data.len() { return Err(AetherError::ParseError("EXR chunk payload EOF".into())); }
        let payload = &data[off + 8..off + 8 + plen];
        let raw = if plen == expected {
            payload.to_vec()
        } else {
            let dec = crate::zlib_decompress(payload, expected + 64)?;
            exr_unpredict_unreorder(&dec)
        };
        if raw.len() < expected {
            return Err(AetherError::ParseError("EXR decoded chunk too short".into()));
        }
        let b_idx = ch_order.iter().position(|c| c == "B");
        let g_idx = ch_order.iter().position(|c| c == "G");
        let r_idx = ch_order.iter().position(|c| c == "R");
        let row_stride = (w as usize) * nch * 4;
        for ly in 0..lines {
            let exr_y = y_start + ly;
            if exr_y >= h { break; }
            let dst_row = (h - 1 - exr_y) as usize;
            let rbase = (ly as usize) * row_stride;
            for x in 0..w as usize {
                let mut rgb = [0.0f32; 3];
                if let Some(ri) = r_idx { let o = rbase + (ri * w as usize + x) * 4; rgb[0] = f32::from_le_bytes(raw[o..o + 4].try_into().unwrap()); }
                if let Some(gi) = g_idx { let o = rbase + (gi * w as usize + x) * 4; rgb[1] = f32::from_le_bytes(raw[o..o + 4].try_into().unwrap()); }
                if let Some(bi) = b_idx { let o = rbase + (bi * w as usize + x) * 4; rgb[2] = f32::from_le_bytes(raw[o..o + 4].try_into().unwrap()); }
                pixels[dst_row * w as usize + x] = rgb;
            }
        }
    }
    Ok((w, h, pixels))
}

#[cfg(test)]
mod import_tests {
    use super::*;

    #[test]
    fn imports_real_blender_522_exr_zip_float32() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_zip_522.exr");
        if !p.exists() { return; }
        let data = std::fs::read(&p).unwrap();
        let (w, h, px) = import_exr_rgb_f32_zip(&data).unwrap();
        assert_eq!((w, h), (32, 16));
        assert!((px[0][2] - 1.5).abs() < 1e-5, "p0={:?}", px[0]);
        assert!((px[31][0] - 1.0).abs() < 1e-5, "p31={:?}", px[31]);
    }

    #[test]
    fn roundtrips_exr_multilayer_aov_zip() {
        let (w, h) = (16u32, 16u32);
        let beauty: Vec<[f32; 3]> = (0..(w * h) as usize).map(|i| [i as f32 / 255.0, 0.5, 1.5]).collect();
        let depth: Vec<f32> = (0..(w * h) as usize).map(|i| 1.0 + i as f32 * 0.01).collect();
        let normals: Vec<[f32; 3]> = (0..(w * h) as usize).map(|_| [0.0, 0.0, 1.0]).collect();
        let bytes = export_exr_multilayer_f32_zip(w, h, &beauty, &depth, &normals).unwrap();
        let (rw, rh, rb, rd, rn) = import_exr_multilayer_f32_zip(&bytes).unwrap();
        assert_eq!((rw, rh), (w, h));
        assert_eq!(rb[7], beauty[7]);
        assert_eq!(rd[7], depth[7]);
        assert_eq!(rn[7], normals[7]);
    }

    #[test]
    fn imports_real_blender_522_multipart_exr_zip() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_ml_zip_522.exr");
        if !p.exists() { return; }
        let bytes = std::fs::read(&p).unwrap();
        let parts = import_exr_multipart_zip(&bytes).unwrap();
        assert!(parts.contains_key("ViewLayer.Combined"), "keys={:?}", parts.keys().collect::<Vec<_>>());
        assert!(parts.contains_key("ViewLayer.Depth"));
        assert!(parts.contains_key("ViewLayer.Normal"));
        let (w, h, chs, planes) = &parts["ViewLayer.Combined"];
        assert_eq!((*w, *h), (16, 16));
        assert_eq!(chs.len(), 4);
        assert_eq!(planes[0].len(), 256);
        let (_, _, dchs, dplanes) = &parts["ViewLayer.Depth"];
        assert_eq!(dchs, &vec!["ViewLayer.Depth.Z".to_string()]);
        assert_eq!(dplanes[0].len(), 256);
    }
}

/// Import a Blender 5.2.2 LTS **MultiPart (`version_flags & 0x10`)** OpenEXR v2 ZIP float32 file,
/// returning `part_name -> (width, height, channel_names, planar_f32_buffers)`.
pub fn import_exr_multipart_zip(
    data: &[u8],
) -> Result<std::collections::BTreeMap<String, (u32, u32, Vec<String>, Vec<Vec<f32>>)>, AetherError> {
    if data.len() < 16 || data[0..4] != EXR_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenEXR magic".into()));
    }
    let flags = (data[5] as u32) | ((data[6] as u32) << 8) | ((data[7] as u32) << 16);
    if (flags & 0x10) == 0 {
        return Err(AetherError::ParseError("Expected OpenEXR MultiPart flag 0x10".into()));
    }
    struct PartHdr {
        name: String,
        w: u32,
        h: u32,
        comp: u8,
        chunk_count: usize,
        channels: Vec<String>,
    }
    let mut parts_hdr = Vec::<PartHdr>::new();
    let mut p = 8usize;
    while p < data.len() {
        if data[p] == 0 {
            p += 1; // end of multi-part headers
            break;
        }
        let mut ph = PartHdr { name: format!("part_{}", parts_hdr.len()), w: 0, h: 0, comp: 0, chunk_count: 0, channels: Vec::new() };
        while p < data.len() && data[p] != 0 {
            let ne = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR attr EOF".into()))?;
            let nm = String::from_utf8_lossy(&data[p..p + ne]).into_owned();
            p += ne + 1;
            let te = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR type EOF".into()))?;
            p += te + 1;
            if p + 4 > data.len() { return Err(AetherError::ParseError("EXR len EOF".into())); }
            let alen = i32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
            p += 4;
            if p + alen > data.len() { return Err(AetherError::ParseError("EXR val EOF".into())); }
            let val = &data[p..p + alen];
            match nm.as_str() {
                "name" => ph.name = String::from_utf8_lossy(val).into_owned(),
                "compression" if alen >= 1 => ph.comp = val[0],
                "chunkCount" if alen >= 4 => ph.chunk_count = i32::from_le_bytes(val[0..4].try_into().unwrap()).max(0) as usize,
                "dataWindow" if alen == 16 => {
                    ph.w = (i32::from_le_bytes(val[8..12].try_into().unwrap()) - i32::from_le_bytes(val[0..4].try_into().unwrap()) + 1).max(0) as u32;
                    ph.h = (i32::from_le_bytes(val[12..16].try_into().unwrap()) - i32::from_le_bytes(val[4..8].try_into().unwrap()) + 1).max(0) as u32;
                }
                "channels" => {
                    let mut cp = 0usize;
                    while cp < val.len() && val[cp] != 0 {
                        let ce = val[cp..].iter().position(|&b| b == 0).unwrap_or(0);
                        ph.channels.push(String::from_utf8_lossy(&val[cp..cp + ce]).into_owned());
                        cp += ce + 17;
                    }
                }
                _ => {}
            }
            p += alen;
        }
        p += 1; // end of this part header
        if ph.chunk_count == 0 && ph.h > 0 {
            ph.chunk_count = ph.h.div_ceil(ZIP_LINES_PER_BLOCK) as usize;
        }
        parts_hdr.push(ph);
    }

    // Read offset tables in part order
    let mut tables = Vec::with_capacity(parts_hdr.len());
    for ph in &parts_hdr {
        let mut offs = Vec::with_capacity(ph.chunk_count);
        for _ in 0..ph.chunk_count {
            if p + 8 > data.len() { return Err(AetherError::ParseError("EXR MultiPart offset table truncated".into())); }
            offs.push(u64::from_le_bytes(data[p..p + 8].try_into().unwrap()) as usize);
            p += 8;
        }
        tables.push(offs);
    }

    let mut out = std::collections::BTreeMap::new();
    for (ph, offs) in parts_hdr.into_iter().zip(tables.into_iter()) {
        if ph.comp != EXR_ZIP_COMPRESSION || ph.w == 0 || ph.h == 0 || ph.channels.is_empty() {
            continue;
        }
        let nch = ph.channels.len();
        let total = (ph.w * ph.h) as usize;
        let mut planes = vec![vec![0.0f32; total]; nch];
        for off in offs {
            // MultiPart chunk header: [part_number: i32][y_coord: i32][packed_size: i32]
            if off + 12 > data.len() { return Err(AetherError::ParseError("EXR MultiPart chunk header EOF".into())); }
            let y_start = i32::from_le_bytes(data[off + 4..off + 8].try_into().unwrap()).max(0) as u32;
            let plen = i32::from_le_bytes(data[off + 8..off + 12].try_into().unwrap()).max(0) as usize;
            let lines = ZIP_LINES_PER_BLOCK.min(ph.h.saturating_sub(y_start));
            let expected = (lines as usize) * (ph.w as usize) * nch * 4;
            if off + 12 + plen > data.len() { return Err(AetherError::ParseError("EXR MultiPart chunk payload EOF".into())); }
            let payload = &data[off + 12..off + 12 + plen];
            let raw = if plen == expected {
                payload.to_vec()
            } else {
                exr_unpredict_unreorder(&crate::zlib_decompress(payload, expected + 64)?)
            };
            let stride = (ph.w as usize) * nch * 4;
            for ly in 0..lines {
                let ey = y_start + ly;
                if ey >= ph.h { break; }
                let dst = (ey as usize) * (ph.w as usize);
                let rb = (ly as usize) * stride;
                for ci in 0..nch {
                    for x in 0..ph.w as usize {
                        let o = rb + (ci * ph.w as usize + x) * 4;
                        if o + 4 <= raw.len() {
                            planes[ci][dst + x] = f32::from_le_bytes(raw[o..o + 4].try_into().unwrap());
                        }
                    }
                }
            }
        }
        out.insert(ph.name, (ph.w, ph.h, ph.channels, planes));
    }
    Ok(out)
}

/// Import a multi-layer AOV OpenEXR v2 ZIP (`beauty.{B,G,R}`, `depth.Z`, `normal.{X,Y,Z}`) float32 file.
pub fn import_exr_multilayer_f32_zip(
    data: &[u8],
) -> Result<(u32, u32, Vec<[f32; 3]>, Vec<f32>, Vec<[f32; 3]>), AetherError> {
    if data.len() < 16 || data[0..4] != EXR_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenEXR magic".into()));
    }
    let mut p = 8usize;
    let (mut w, mut h, mut comp) = (0u32, 0u32, 0u8);
    let mut ch_order = Vec::<String>::new();
    while p < data.len() && data[p] != 0 {
        let ne = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR attr EOF".into()))?;
        let name = String::from_utf8_lossy(&data[p..p + ne]).into_owned();
        p += ne + 1;
        let te = data[p..].iter().position(|&b| b == 0).ok_or_else(|| AetherError::ParseError("EXR type EOF".into()))?;
        p += te + 1;
        let alen = i32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
        p += 4;
        let val = &data[p..p + alen];
        if name == "dataWindow" && alen == 16 {
            w = (i32::from_le_bytes(val[8..12].try_into().unwrap()) - i32::from_le_bytes(val[0..4].try_into().unwrap()) + 1).max(0) as u32;
            h = (i32::from_le_bytes(val[12..16].try_into().unwrap()) - i32::from_le_bytes(val[4..8].try_into().unwrap()) + 1).max(0) as u32;
        } else if name == "compression" && alen >= 1 {
            comp = val[0];
        } else if name == "channels" {
            let mut cp = 0usize;
            while cp < val.len() && val[cp] != 0 {
                let ce = val[cp..].iter().position(|&b| b == 0).unwrap_or(0);
                ch_order.push(String::from_utf8_lossy(&val[cp..cp + ce]).into_owned());
                cp += ce + 17;
            }
        }
        p += alen;
    }
    if comp != EXR_ZIP_COMPRESSION || w == 0 || h == 0 || ch_order.is_empty() {
        return Err(AetherError::ParseError("Invalid multilayer ZIP EXR header".into()));
    }
    p += 1;
    let nch = ch_order.len();
    let num_chunks = h.div_ceil(ZIP_LINES_PER_BLOCK) as usize;
    let total = (w * h) as usize;
    let (mut beauty, mut depth, mut normals) = (vec![[0.0f32; 3]; total], vec![0.0f32; total], vec![[0.0f32; 3]; total]);
    let idx_of = |nm: &str| ch_order.iter().position(|c| c == nm);
    for ci in 0..num_chunks {
        let off = u64::from_le_bytes(data[p + ci * 8..p + ci * 8 + 8].try_into().unwrap()) as usize;
        let y_start = i32::from_le_bytes(data[off..off + 4].try_into().unwrap()) as u32;
        let plen = i32::from_le_bytes(data[off + 4..off + 8].try_into().unwrap()) as usize;
        let lines = ZIP_LINES_PER_BLOCK.min(h.saturating_sub(y_start));
        let expected = (lines as usize) * (w as usize) * nch * 4;
        let payload = &data[off + 8..off + 8 + plen];
        let raw = if plen == expected { payload.to_vec() } else { exr_unpredict_unreorder(&crate::zlib_decompress(payload, expected + 64)?) };
        let stride = (w as usize) * nch * 4;
        for ly in 0..lines {
            let exr_y = y_start + ly;
            if exr_y >= h { break; }
            let dst = ((h - 1 - exr_y) as usize) * (w as usize);
            let rb = (ly as usize) * stride;
            let get = |ci_opt: Option<usize>, x: usize| ci_opt.map(|k| { let o = rb + (k * w as usize + x) * 4; f32::from_le_bytes(raw[o..o + 4].try_into().unwrap()) }).unwrap_or(0.0);
            for x in 0..w as usize {
                beauty[dst + x] = [get(idx_of("beauty.R"), x), get(idx_of("beauty.G"), x), get(idx_of("beauty.B"), x)];
                depth[dst + x] = get(idx_of("depth.Z"), x);
                normals[dst + x] = [get(idx_of("normal.X"), x), get(idx_of("normal.Y"), x), get(idx_of("normal.Z"), x)];
            }
        }
    }
    Ok((w, h, beauty, depth, normals))
}

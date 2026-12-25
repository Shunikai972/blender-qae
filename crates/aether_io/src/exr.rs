//! Pure-Rust uncompressed OpenEXR v2 (`.exr`) scanline RGB/RGBA float32 writer & reader.
//! Conforms to the OpenEXR file layout specification (magic `0x01312F76`, little-endian attributes,
//! channel list sorted alphabetically `A`/`B`/`G`/`R`, offset table, planar float32 scanlines).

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

fn push_channel(chlist: &mut Vec<u8>, name: &str) {
    chlist.extend_from_slice(name.as_bytes());
    chlist.push(0);
    // pixelType: 2 = FLOAT (32-bit IEEE 754)
    chlist.extend_from_slice(&2i32.to_le_bytes());
    // pLinear: 0, reserved: 3 bytes
    chlist.extend_from_slice(&[0u8; 4]);
    // xSampling = 1, ySampling = 1
    chlist.extend_from_slice(&1i32.to_le_bytes());
    chlist.extend_from_slice(&1i32.to_le_bytes());
}

fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;
    if exp == 255 {
        return sign | 0x7C00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7C00;
    }
    if half_exp <= 0 {
        return sign;
    }
    sign | ((half_exp as u16) << 10) | ((mant >> 13) as u16)
}

fn push_channel_half(chlist: &mut Vec<u8>, name: &str) {
    chlist.extend_from_slice(name.as_bytes());
    chlist.push(0);
    // pixelType: 1 = HALF (16-bit IEEE 754)
    chlist.extend_from_slice(&1i32.to_le_bytes());
    chlist.extend_from_slice(&[0u8; 4]);
    chlist.extend_from_slice(&1i32.to_le_bytes());
    chlist.extend_from_slice(&1i32.to_le_bytes());
}

/// Export linear HDR RGBA image as uncompressed OpenEXR v2 half-float (`f16`, Blender default!).
pub fn export_exr_rgba_f16(width: u32, height: u32, pixels: &[[f32; 4]]) -> Result<Vec<u8>, AetherError> {
    if width == 0 || height == 0 || pixels.len() != (width as usize * height as usize) {
        return Err(AetherError::InvalidInput("EXR dimensions do not match RGBA buffer length".into()));
    }
    let mut out = Vec::with_capacity(512 + pixels.len() * 8 + height as usize * 16);
    out.extend_from_slice(&EXR_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());
    let mut chlist = Vec::new();
    for ch in ["A", "B", "G", "R"] { push_channel_half(&mut chlist, ch); }
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);
    push_attr(&mut out, "compression", "compression", &[0u8]);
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
    let payload_size = (width as usize * 2 * 4) as i32;
    for y in 0..height {
        let chunk_off = out.len() as u64;
        let t_off = table_pos + y as usize * 8;
        out[t_off..t_off + 8].copy_from_slice(&chunk_off.to_le_bytes());
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&payload_size.to_le_bytes());
        let row = &pixels[(y * width) as usize..((y + 1) * width) as usize];
        // Alphabetical channel order: A, B, G, R
        for ch in [3usize, 2, 1, 0] {
            for px in row {
                out.extend_from_slice(&f32_to_f16_bits(px[ch]).to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// Export linear HDR RGB image (`pixels.len() == width * height`) as uncompressed OpenEXR scanline float32.
pub fn export_exr_rgb_f32(width: u32, height: u32, pixels: &[[f32; 3]]) -> Result<Vec<u8>, AetherError> {
    if width == 0 || height == 0 || pixels.len() != (width as usize * height as usize) {
        return Err(AetherError::InvalidInput("EXR dimensions do not match pixel buffer length".into()));
    }
    let mut out = Vec::with_capacity(512 + pixels.len() * 12 + height as usize * 16);
    out.extend_from_slice(&EXR_MAGIC);
    // Version 2, single-part scanline flags = 0
    out.extend_from_slice(&2u32.to_le_bytes());

    // Required header attribute: channels (alphabetical order: B, G, R)
    let mut chlist = Vec::new();
    push_channel(&mut chlist, "B");
    push_channel(&mut chlist, "G");
    push_channel(&mut chlist, "R");
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);

    // compression: 0 = NO_COMPRESSION
    push_attr(&mut out, "compression", "compression", &[0u8]);

    let mut box2i = [0u8; 16];
    box2i[0..4].copy_from_slice(&0i32.to_le_bytes());
    box2i[4..8].copy_from_slice(&0i32.to_le_bytes());
    box2i[8..12].copy_from_slice(&((width - 1) as i32).to_le_bytes());
    box2i[12..16].copy_from_slice(&((height - 1) as i32).to_le_bytes());
    push_attr(&mut out, "dataWindow", "box2i", &box2i);
    push_attr(&mut out, "displayWindow", "box2i", &box2i);

    // lineOrder: 0 = INCREASING_Y
    push_attr(&mut out, "lineOrder", "lineOrder", &[0u8]);
    push_attr(&mut out, "pixelAspectRatio", "float", &1.0_f32.to_le_bytes());
    push_attr(&mut out, "screenWindowCenter", "v2f", &[0u8; 8]);
    push_attr(&mut out, "screenWindowWidth", "float", &1.0_f32.to_le_bytes());
    // End of header
    out.push(0);

    // Scanline offset table placeholder (`height` uint64 offsets)
    let table_pos = out.len();
    out.resize(table_pos + height as usize * 8, 0);

    let row_channel_bytes = width as usize * 4;
    let payload_size = (row_channel_bytes * 3) as i32;
    for y in 0..height {
        let chunk_off = out.len() as u64;
        let t_off = table_pos + y as usize * 8;
        out[t_off..t_off + 8].copy_from_slice(&chunk_off.to_le_bytes());

        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&payload_size.to_le_bytes());
        let row = &pixels[(y * width) as usize..((y + 1) * width) as usize];
        // Planar channels in alphabetical order: B, G, R
        for ch in [2usize, 1, 0] {
            for px in row {
                out.extend_from_slice(&px[ch].to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// Export multi-layer AOV linear HDR scanline OpenEXR v2 (`beauty.{B,G,R}`, `depth.Z`, `normal.{X,Y,Z}`).
/// Channel names are sorted strictly alphabetically per OpenEXR spec (`beauty.B`, `beauty.G`, `beauty.R`,
/// `depth.Z`, `normal.X`, `normal.Y`, `normal.Z`).
pub fn export_exr_multilayer_f32(
    width: u32,
    height: u32,
    rgb: &[[f32; 3]],
    depth: &[f32],
    normals: &[[f32; 3]],
) -> Result<Vec<u8>, AetherError> {
    let expected = width as usize * height as usize;
    if width == 0 || height == 0 || rgb.len() != expected || depth.len() != expected || normals.len() != expected {
        return Err(AetherError::InvalidInput("Multi-layer EXR buffer sizes do not match dimensions".into()));
    }
    let mut out = Vec::with_capacity(1024 + expected * 28 + height as usize * 16);
    out.extend_from_slice(&EXR_MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());

    let mut chlist = Vec::new();
    for ch in ["beauty.B", "beauty.G", "beauty.R", "depth.Z", "normal.X", "normal.Y", "normal.Z"] {
        push_channel(&mut chlist, ch);
    }
    chlist.push(0);
    push_attr(&mut out, "channels", "chlist", &chlist);
    push_attr(&mut out, "compression", "compression", &[0u8]);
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
    let payload_size = (width as usize * 4 * 7) as i32;
    for y in 0..height {
        let chunk_off = out.len() as u64;
        let t_off = table_pos + y as usize * 8;
        out[t_off..t_off + 8].copy_from_slice(&chunk_off.to_le_bytes());
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&payload_size.to_le_bytes());
        let st = (y * width) as usize;
        let en = st + width as usize;
        // beauty.B, beauty.G, beauty.R
        for ch in [2usize, 1, 0] {
            for px in &rgb[st..en] { out.extend_from_slice(&px[ch].to_le_bytes()); }
        }
        // depth.Z
        for &d in &depth[st..en] { out.extend_from_slice(&d.to_le_bytes()); }
        // normal.X, normal.Y, normal.Z
        for ch in [0usize, 1, 2] {
            for n in &normals[st..en] { out.extend_from_slice(&n[ch].to_le_bytes()); }
        }
    }
    Ok(out)
}

/// Read dimensions, channel count, and RGB float32 pixels from an uncompressed OpenEXR scanline file.
pub fn import_exr_rgb_f32(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 3]>), AetherError> {
    if bytes.len() < 16 || bytes[0..4] != EXR_MAGIC {
        return Err(AetherError::ParseError("Invalid OpenEXR magic".into()));
    }
    let mut off = 8usize;
    let mut data_w = (0i32, 0i32, 0i32, 0i32);
    let mut compression = 255u8;
    while off < bytes.len() {
        let name_end = bytes[off..].iter().position(|&b| b == 0)
            .ok_or_else(|| AetherError::ParseError("Truncated EXR header attr name".into()))?;
        if name_end == 0 {
            off += 1;
            break;
        }
        let name = std::str::from_utf8(&bytes[off..off + name_end]).unwrap_or("");
        off += name_end + 1;
        let type_end = bytes[off..].iter().position(|&b| b == 0)
            .ok_or_else(|| AetherError::ParseError("Truncated EXR header attr type".into()))?;
        off += type_end + 1;
        if off + 4 > bytes.len() {
            return Err(AetherError::ParseError("Truncated EXR attr length".into()));
        }
        let len = i32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        if off + len > bytes.len() {
            return Err(AetherError::ParseError("Truncated EXR attr value".into()));
        }
        let val = &bytes[off..off + len];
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
    if compression != 0 {
        return Err(AetherError::InvalidInput(format!("Only uncompressed EXR supported (got compression={compression})")));
    }
    let width = (data_w.2 - data_w.0 + 1).max(0) as u32;
    let height = (data_w.3 - data_w.1 + 1).max(0) as u32;
    if width == 0 || height == 0 {
        return Err(AetherError::ParseError("Invalid EXR dataWindow".into()));
    }
    let table_pos = off;
    let mut pixels = vec![[0.0_f32; 3]; (width * height) as usize];
    for row_i in 0..height as usize {
        let t_off = table_pos + row_i * 8;
        if t_off + 8 > bytes.len() {
            return Err(AetherError::ParseError("Truncated EXR offset table".into()));
        }
        let c_off = u64::from_le_bytes(bytes[t_off..t_off + 8].try_into().unwrap()) as usize;
        if c_off + 8 > bytes.len() {
            return Err(AetherError::ParseError("Truncated EXR scanline chunk".into()));
        }
        let y = i32::from_le_bytes(bytes[c_off..c_off + 4].try_into().unwrap()) - data_w.1;
        let pay_len = i32::from_le_bytes(bytes[c_off + 4..c_off + 8].try_into().unwrap()) as usize;
        let pay = &bytes[c_off + 8..(c_off + 8 + pay_len).min(bytes.len())];
        let stride = width as usize * 4;
        if pay.len() < stride * 3 || y < 0 || y >= height as i32 {
            continue;
        }
        for x in 0..width as usize {
            let b = f32::from_le_bytes(pay[x * 4..x * 4 + 4].try_into().unwrap());
            let g = f32::from_le_bytes(pay[stride + x * 4..stride + x * 4 + 4].try_into().unwrap());
            let r = f32::from_le_bytes(pay[stride * 2 + x * 4..stride * 2 + x * 4 + 4].try_into().unwrap());
            pixels[y as usize * width as usize + x] = [r, g, b];
        }
    }
    Ok((width, height, pixels))
}

pub fn f16_bits_to_f32(h: u16) -> f32 {
    let sign = ((h as u32) & 0x8000) << 16;
    let exp = ((h >> 10) & 0x1F) as i32;
    let mant = (h & 0x03FF) as u32;
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut m = mant;
        let mut e = -14i32;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03FF;
        return f32::from_bits(sign | (((e + 127) as u32) << 23) | (m << 13));
    }
    if exp == 31 {
        return f32::from_bits(sign | 0x7F80_0000 | (mant << 13));
    }
    f32::from_bits(sign | (((exp - 15 + 127) as u32) << 23) | (mant << 13))
}

/// Scanline half RGBA, raw, ZIP, PIZ, DWAA or DWAB. Bottom row first.
pub fn import_exr_rgba_f16(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 4]>), AetherError> {
    let bad = || AetherError::ParseError("Invalid RGBA half scanline EXR".into());
    let uint = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
    let int = |b: &[u8]| uint(b) as i32;
    if bytes.len() < 9 || bytes[..4] != EXR_MAGIC || uint(&bytes[4..8]) & !0x400 != 2 {
        return Err(bad());
    }
    let mut rest = &bytes[8..];
    let (mut window, mut codec, mut channels) = (None, None, Vec::new());
    while rest.first() != Some(&0) {
        let mut fields = rest.splitn(3, |&b| b == 0);
        let name = fields.next().ok_or_else(bad)?;
        let _ty = fields.next().ok_or_else(bad)?;
        rest = fields.next().ok_or_else(bad)?;
        let n = uint(rest.get(..4).ok_or_else(bad)?) as usize;
        let v = rest.get(4..4 + n).ok_or_else(bad)?;
        rest = &rest[4 + n..];
        match name {
            b"dataWindow" if n == 16 => {
                window = Some((int(&v[..4]), int(&v[4..8]), int(&v[8..12]), int(&v[12..])))
            }
            b"compression" if n == 1 => codec = Some(v[0]),
            b"channels" if n == 73 && v[72] == 0 => {
                for c in v[..72].chunks_exact(18) {
                    let k = b"RGBA".iter().position(|&x| x == c[0]).ok_or_else(bad)?;
                    if channels.contains(&k)
                        || c[1] != 0
                        || uint(&c[2..6]) != 1
                        || uint(&c[10..14]) != 1
                        || uint(&c[14..]) != 1
                    {
                        return Err(bad());
                    }
                    channels.push(k);
                }
            }
            _ => {}
        }
    }
    let block = match codec {
        Some(0) => 1,
        Some(3) => 16,
        Some(4 | 8 | 9) => 32,
        _ => return Err(bad()),
    };
    let (x0, y0, x1, y1) = window.ok_or_else(bad)?;
    let size = |a: i32, b: i32| usize::try_from(i64::from(b) - i64::from(a) + 1).map_err(|_| bad());
    let (w, h) = (size(x0, x1)?, size(y0, y1)?);
    let count = w.checked_mul(h).ok_or_else(bad)?;
    if count == 0 || count > 67108864 || channels.len() != 4 {
        return Err(bad());
    }
    if matches!(codec,Some(4|8|9)) {return crate::exr_codec::decode_half(bytes);}
    let table = rest.get(1..1 + 8 * h.div_ceil(block)).ok_or_else(bad)?;
    let mut pixels = vec![[0.0; 4]; count];
    let mut seen = vec![false; table.len() / 8];
    for entry in table.chunks_exact(8) {
        let offset = u64::from_le_bytes(entry.try_into().unwrap()) as usize;
        let chunk = bytes.get(offset..).filter(|c| c.len() >= 8).ok_or_else(bad)?;
        let y = (i64::from(int(&chunk[..4])) - i64::from(y0)) as usize;
        if y >= h || y % block != 0 || std::mem::replace(&mut seen[y / block], true) {
            return Err(bad());
        }
        let n = uint(&chunk[4..8]) as usize;
        let payload = chunk.get(8..8 + n).ok_or_else(bad)?;
        let expected = (h - y).min(block) * w * 8;
        let decoded;
        let raw = if n == expected {
            payload
        } else if block == 16 && n < expected {
            let data = crate::zlib_decompress(payload, expected)?;
            if data.len() != expected {
                return Err(bad());
            }
            decoded = crate::exr_zip::exr_unpredict_unreorder(&data);
            &decoded[..]
        } else {
            return Err(bad());
        };
        for (dy, row) in raw.chunks_exact(w * 8).enumerate() {
            let dst = (h - y - dy - 1) * w;
            for (&channel, plane) in channels.iter().zip(row.chunks_exact(w * 2)) {
                for (x, pair) in plane.chunks_exact(2).enumerate() {
                    pixels[dst + x][channel] = f16_bits_to_f32(u16::from_le_bytes([pair[0], pair[1]]));
                }
            }
        }
    }
    Ok((w as u32, h as u32, pixels))
}

#[test]
fn rejects_partial_half_chunks_and_wrong_channel_type() {
    let mut data = export_exr_rgba_f16(1, 1, &[[1.0; 4]]).unwrap();
    assert!(import_exr_rgba_f16(&data[..data.len() - 1]).is_err());
    let first = data.windows(6).position(|w| w == [65, 0, 1, 0, 0, 0]).unwrap();
    data[first + 2] = 2;
    assert!(import_exr_rgba_f16(&data).is_err());
}

#[cfg(test)]
mod f16_tests {
    use super::*;

    #[test]
    fn roundtrips_openexr_rgba_half_float() {
        let px = vec![[1.0_f32, 0.5, 0.25, 1.0], [2.0, 0.0, 0.125, 0.75]];
        let bytes = export_exr_rgba_f16(2, 1, &px).unwrap();
        let (w, h, out) = import_exr_rgba_f16(&bytes).unwrap();
        assert_eq!((w, h), (2, 1));
        for i in 0..2 {
            for c in 0..4 {
                assert!((out[i][c] - px[i][c]).abs() < 1e-3, "px[{i}][{c}]: {} vs {}", out[i][c], px[i][c]);
            }
        }
    }

    #[test]
    fn imports_real_blender_522_exr_rgba_f16() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_f16_522.exr");
        if !p.exists() { return; }
        let bytes = std::fs::read(&p).unwrap();
        let (w, h, px) = import_exr_rgba_f16(&bytes).unwrap();
        assert_eq!((w, h), (16, 8));
        // Matches bottom-up Blender `img.pixels` order: y=0 -> row 0 (G=0), y=7 -> row 7 (G=1).
        let c00 = px[0];
        let c10 = px[15];
        let c01 = px[7 * 16];
        let c11 = px[7 * 16 + 15];
        assert!((c00[0] - 0.0).abs() < 1e-2 && (c00[1] - 0.0).abs() < 1e-2 && (c00[2] - 1.5).abs() < 1e-2 && (c00[3] - 0.75).abs() < 1e-2, "c00={c00:?}");
        assert!((c10[0] - 1.0).abs() < 1e-2 && (c10[1] - 0.0).abs() < 1e-2 && (c10[2] - 1.5).abs() < 1e-2 && (c10[3] - 0.75).abs() < 1e-2, "c10={c10:?}");
        assert!((c01[0] - 0.0).abs() < 1e-2 && (c01[1] - 1.0).abs() < 1e-2 && (c01[2] - 1.5).abs() < 1e-2 && (c01[3] - 0.75).abs() < 1e-2, "c01={c01:?}");
        assert!((c11[0] - 1.0).abs() < 1e-2 && (c11[1] - 1.0).abs() < 1e-2 && (c11[2] - 1.5).abs() < 1e-2 && (c11[3] - 0.75).abs() < 1e-2, "c11={c11:?}");
    }
}

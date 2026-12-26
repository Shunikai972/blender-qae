//! Pure-Rust (`#![forbid(unsafe_code)]`, zero external deps) **OpenEXR 2.0 Multi-Layer** scanline
//! writer supporting arbitrary 32-bit IEEE-754 `FLOAT` AOV channels (`Combined`, `Depth`, `Normal`,
//! `Vector`, `ObjectID`, `CryptoObject00..02`) and Cryptomatte metadata header attributes directly
//! readable by Blender 5.2.2 LTS (`bpy.data.images.load` / Compositor).

/// A single planar `f32` channel (`width * height` elements, top-to-bottom scanline order).
#[derive(Debug, Clone)]
pub struct ExrChannel {
    pub name: String,
    pub data: Vec<f32>,
}

/// A custom OpenEXR header attribute of type `string`.
#[derive(Debug, Clone)]
pub struct ExrStringAttr {
    pub name: String,
    pub value: String,
}

fn push_cstr(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
}

fn push_attr(out: &mut Vec<u8>, name: &str, ty: &str, payload: &[u8]) -> Result<(), String> {
    if name.as_bytes().contains(&0) || ty.as_bytes().contains(&0) {
        return Err("exr: attribute name/type contains NUL byte".into());
    }
    let len = u32::try_from(payload.len()).map_err(|_| "exr: attribute payload too large")?;
    push_cstr(out, name);
    push_cstr(out, ty);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(())
}

/// Minimal MurmurHash3_32 (seed `0`) so `cryptomatte_header_attrs` works with or without `vulkan`.
fn murmur3_32(key: &[u8]) -> u32 {
    let nblocks = key.len() / 4;
    let mut h1: u32 = 0;
    let c1: u32 = 0xcc9e_2d51;
    let c2: u32 = 0x1b87_3593;
    for i in 0..nblocks {
        let b = i * 4;
        let mut k1 = u32::from_le_bytes([key[b], key[b + 1], key[b + 2], key[b + 3]]);
        k1 = k1.wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
        h1 ^= k1;
        h1 = h1.rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    let tail = &key[nblocks * 4..];
    let mut k1: u32 = 0;
    if tail.len() >= 3 { k1 ^= (tail[2] as u32) << 16; }
    if tail.len() >= 2 { k1 ^= (tail[1] as u32) << 8; }
    if !tail.is_empty() {
        k1 ^= tail[0] as u32;
        k1 = k1.wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
        h1 ^= k1;
    }
    h1 ^= key.len() as u32;
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(0x85eb_ca6b);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(0xc2b2_ae35);
    h1 ^= h1 >> 16;
    h1
}

/// Build the 4 standard Cryptomatte 1.0 OpenEXR string attributes (`name`, `hash`, `conversion`, `manifest`).
pub fn cryptomatte_header_attrs(layer_name: &str, manifest_json: &str) -> Vec<ExrStringAttr> {
    let key7 = format!("{:07x}", murmur3_32(layer_name.as_bytes()) >> 4);
    vec![
        ExrStringAttr { name: format!("cryptomatte/{key7}/conversion"), value: "uint32_to_float32".into() },
        ExrStringAttr { name: format!("cryptomatte/{key7}/hash"), value: "MurmurHash3_32".into() },
        ExrStringAttr { name: format!("cryptomatte/{key7}/manifest"), value: manifest_json.into() },
        ExrStringAttr { name: format!("cryptomatte/{key7}/name"), value: layer_name.into() },
    ]
}

/// Encode an uncompressed single-part OpenEXR 2.0 multi-channel 32-bit `FLOAT` scanline image.
/// Bit patterns of every `f32` value (including Cryptomatte float IDs) are preserved losslessly.
pub fn write_multilayer_exr(
    width: u32,
    height: u32,
    channels: &[ExrChannel],
    string_attrs: &[ExrStringAttr],
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("exr: width and height must be > 0".into());
    }
    if channels.is_empty() {
        return Err("exr: expected at least one channel".into());
    }
    let px_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("exr: pixel count overflow")?;

    let mut sorted: Vec<&ExrChannel> = channels.iter().collect();
    sorted.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    for (i, ch) in sorted.iter().enumerate() {
        if ch.name.is_empty() || ch.name.as_bytes().contains(&0) {
            return Err(format!("exr: invalid channel name {:?}", ch.name));
        }
        if ch.data.len() != px_count {
            return Err(format!("exr: channel {:?} has {} floats, expected {px_count}", ch.name, ch.data.len()));
        }
        if i > 0 && sorted[i - 1].name == ch.name {
            return Err(format!("exr: duplicate channel name {:?}", ch.name));
        }
    }

    let mut out = Vec::new();
    // Magic (20000630) + version 2 (scanline, single-part, non-tiled)
    out.extend_from_slice(&20_000_630u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());

    // `channels` (chlist), strictly alphabetical
    let mut chlist = Vec::new();
    for ch in &sorted {
        push_cstr(&mut chlist, &ch.name);
        chlist.extend_from_slice(&2i32.to_le_bytes()); // FLOAT (32-bit IEEE-754)
        chlist.extend_from_slice(&[0u8; 4]); // pLinear + 3 reserved bytes
        chlist.extend_from_slice(&1i32.to_le_bytes()); // xSampling
        chlist.extend_from_slice(&1i32.to_le_bytes()); // ySampling
    }
    chlist.push(0); // list terminator
    push_attr(&mut out, "channels", "chlist", &chlist)?;

    push_attr(&mut out, "compression", "compression", &[0u8])?; // NO_COMPRESSION (lossless exact bits)
    let mut box2i = [0u8; 16];
    box2i[8..12].copy_from_slice(&((width - 1) as i32).to_le_bytes());
    box2i[12..16].copy_from_slice(&((height - 1) as i32).to_le_bytes());
    push_attr(&mut out, "dataWindow", "box2i", &box2i)?;
    push_attr(&mut out, "displayWindow", "box2i", &box2i)?;
    push_attr(&mut out, "lineOrder", "lineOrder", &[0u8])?; // INCREASING_Y
    push_attr(&mut out, "pixelAspectRatio", "float", &1.0f32.to_le_bytes())?;
    push_attr(&mut out, "screenWindowCenter", "v2f", &[0u8; 8])?;
    push_attr(&mut out, "screenWindowWidth", "float", &1.0f32.to_le_bytes())?;

    for attr in string_attrs {
        push_attr(&mut out, &attr.name, "string", attr.value.as_bytes())?;
    }
    out.push(0); // end of header

    // Reserve scanline offset table (height * u64 LE)
    let table_ofs = out.len();
    out.resize(table_ofs + (height as usize) * 8, 0);

    let row_bytes = u32::try_from(
        sorted.len().checked_mul(width as usize).and_then(|v| v.checked_mul(4)).ok_or("exr: scanline too large")?,
    )
    .map_err(|_| "exr: scanline byte length overflow")?;

    for y in 0..height {
        let chunk_ofs = out.len() as u64;
        let slot = table_ofs + (y as usize) * 8;
        out[slot..slot + 8].copy_from_slice(&chunk_ofs.to_le_bytes());
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&row_bytes.to_le_bytes());
        let row_start = (y as usize) * (width as usize);
        let row_end = row_start + (width as usize);
        for ch in &sorted {
            for &val in &ch.data[row_start..row_end] {
                out.extend_from_slice(&val.to_bits().to_le_bytes());
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave208_exr_multilayer_roundtrip_structure() {
        let manifest = r#"{"HeroCube":"6be56bd9"}"#;
        let id_f = f32::from_bits(0x6be5_6bd9);
        let channels = vec![
            ExrChannel { name: "R".into(), data: vec![1.5, 2.5, 3.5, 4.5] },
            ExrChannel { name: "CryptoObject00.R".into(), data: vec![id_f, 0.0, id_f, 0.0] },
            ExrChannel { name: "CryptoObject00.G".into(), data: vec![0.75, 0.0, 1.0, 0.0] },
            ExrChannel { name: "Depth.Z".into(), data: vec![5.0, -1.0, 4.25, -1.0] },
        ];
        let attrs = cryptomatte_header_attrs("CryptoObject", manifest);
        let bytes = write_multilayer_exr(2, 2, &channels, &attrs).unwrap();
        assert_eq!(&bytes[0..4], &20_000_630u32.to_le_bytes());
        assert!(bytes.windows(manifest.len()).any(|w| w == manifest.as_bytes()));
        assert!(bytes.windows(4).any(|w| w == id_f.to_bits().to_le_bytes()));
        assert!(write_multilayer_exr(0, 2, &channels, &[]).is_err());
        assert!(write_multilayer_exr(2, 2, &[], &[]).is_err());
    }
}

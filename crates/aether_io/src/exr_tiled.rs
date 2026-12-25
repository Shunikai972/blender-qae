//! Single-part tiled RGBA and deep OpenEXR, with bounded decoding.
use crate::exr::f16_bits_to_f32;
use aether_core::AetherError;

#[derive(Debug, Clone)]
pub struct ExrTiledInfo {
    pub width: u32,
    pub height: u32,
    pub tile_x: u32,
    pub tile_y: u32,
    pub is_deep: bool,
    pub tiled: bool,
    pub tile_mode: u8,
    pub origin: [i32; 2],
    pub header_end: usize,
    pub compression: u8,
    pub channels: Vec<(String, u32)>,
}

fn cstr(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let i = b.iter().position(|&x| x == 0)?;
    Some((&b[..i], &b[i + 1..]))
}

/// Parse OpenEXR header attributes to detect tiled (`0x200`) and deep (`0x800`) images.
pub fn inspect_exr_tiled_header(bytes: &[u8]) -> Result<ExrTiledInfo, AetherError> {
    let bad = || AetherError::ParseError("Invalid OpenEXR tiled header".into());
    if bytes.len() < 16 || &bytes[..4] != b"\x76\x2f\x31\x01" {
        return Err(bad());
    }
    let ver = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if ver & 0x1000 != 0 {
        return Err(bad());
    }
    let mut tile_mode = 0;
    let is_deep = (ver & 0x800) != 0;
    let mut rest = &bytes[8..];
    let mut data_win: Option<(i32, i32, i32, i32)> = None;
    let mut tiles: Option<(u32, u32)> = None;
    let mut compression = 0u8;
    let mut channels = Vec::new();
    loop {
        if rest.first() == Some(&0) {
            break;
        }
        let (name, r1) = cstr(rest).ok_or_else(bad)?;
        let (_ty, r2) = cstr(r1).ok_or_else(bad)?;
        let sz = u32::from_le_bytes(r2.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
        let val = r2.get(4..4 + sz).ok_or_else(bad)?;
        rest = &r2[4 + sz..];
        match name {
            b"dataWindow" if sz == 16 => {
                data_win = Some((
                    i32::from_le_bytes(val[0..4].try_into().unwrap()),
                    i32::from_le_bytes(val[4..8].try_into().unwrap()),
                    i32::from_le_bytes(val[8..12].try_into().unwrap()),
                    i32::from_le_bytes(val[12..16].try_into().unwrap()),
                ));
            }
            b"tiles" if sz >= 9 => {
                tile_mode = val[8];
                tiles = Some((
                    u32::from_le_bytes(val[0..4].try_into().unwrap()),
                    u32::from_le_bytes(val[4..8].try_into().unwrap()),
                ));
            }
            b"compression" if sz == 1 => compression = val[0],
            b"channels" => {
                let mut cr = val;
                while cr.first() != Some(&0) && !cr.is_empty() {
                    let (cn, c1) = cstr(cr).ok_or_else(bad)?;
                    if c1.len() < 16 {
                        return Err(bad());
                    }
                    let pty = u32::from_le_bytes(c1[0..4].try_into().unwrap());
                    if !matches!(pty, 0..=2) || c1[8..16] != [1, 0, 0, 0, 1, 0, 0, 0] {
                        return Err(bad());
                    }
                    channels.push((String::from_utf8_lossy(cn).into_owned(), pty));
                    cr = &c1[16..];
                }
            }
            _ => {}
        }
    }
    let (x0, y0, x1, y1) = data_win.ok_or_else(bad)?;
    let w = u32::try_from(i64::from(x1) - i64::from(x0) + 1).map_err(|_| bad())?;
    let h = u32::try_from(i64::from(y1) - i64::from(y0) + 1).map_err(|_| bad())?;
    let (tile_x, tile_y) = tiles.unwrap_or((w, h));
    if w == 0 || h == 0 || tile_x == 0 || tile_y == 0 || channels.is_empty() || channels.len() > 256
    {
        return Err(bad());
    }
    Ok(ExrTiledInfo {
        tiled: tiles.is_some(),
        origin: [x0, y0],
        tile_mode,
        header_end: bytes.len() - rest.len() + 1,
        width: w,
        height: h,
        tile_x,
        tile_y,
        is_deep,
        compression,
        channels,
    })
}

/// Read an uncompressed (`0`) or ZIP (`3`) single-level tiled OpenEXR RGBA half/float image.
pub fn import_exr_tiled_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 4]>), AetherError> {
    import_exr_tiled_level(bytes, 0)
}

/// Decode a requested mip level, with EXR ROUND_DOWN or ROUND_UP.
pub fn import_exr_tiled_level(
    bytes: &[u8],
    level: u32,
) -> Result<(u32, u32, Vec<[f32; 4]>), AetherError> {
    import_exr_tiled_levels(bytes, level, level)
}

/// Independent horizontal/vertical levels for RIPMAP_LEVELS.
/// ONE_LEVEL permits only (0,0), MIPMAP_LEVELS only diagonal levels.
pub fn import_exr_tiled_levels(
    bytes: &[u8],
    lx: u32,
    ly: u32,
) -> Result<(u32, u32, Vec<[f32; 4]>), AetherError> {
    let bad = || AetherError::ParseError("Invalid OpenEXR tiled RGBA payload".into());
    let ver = u32::from_le_bytes(bytes.get(4..8).ok_or_else(bad)?.try_into().unwrap());
    if (ver & 0x200) == 0 || (ver & 0x800) != 0 {
        return Err(bad());
    }
    let mut info = inspect_exr_tiled_header(bytes)?;
    if !info.tiled
        || !matches!(info.tile_mode, 0 | 1 | 2 | 16 | 17 | 18)
        || !matches!(info.compression, 0 | 2 | 3)
        || lx > 32
        || ly > 32
    {
        return Err(bad());
    }
    let levels = |mut size: u32| {
        let mut dims = vec![size];
        while size > 1 {
            size = if info.tile_mode & 16 != 0 {
                size.div_ceil(2)
            } else {
                size / 2
            };
            dims.push(size);
        }
        dims
    };
    let xs = levels(info.width);
    let ys = levels(info.height);
    let mut offset = None;
    let mut table_end = info.header_end;
    // OpenEXR stores all X levels for each Y level, then tiles in scanline order.
    let mut visit = |x: usize, y: usize| -> Result<(), AetherError> {
        let w = xs.get(x).copied().unwrap_or(1);
        let h = ys.get(y).copied().unwrap_or(1);
        if (x, y) == (lx as usize, ly as usize) {
            offset = Some((table_end, w, h));
        }
        let count = (w.div_ceil(info.tile_x) as usize)
            .checked_mul(h.div_ceil(info.tile_y) as usize)
            .ok_or_else(bad)?;
        table_end = table_end
            .checked_add(count.checked_mul(8).ok_or_else(bad)?)
            .filter(|v| *v <= bytes.len())
            .ok_or_else(bad)?;
        Ok(())
    };
    match info.tile_mode & 15 {
        0 => visit(0, 0)?,
        1 => {
            for i in 0..xs.len().max(ys.len()) {
                visit(i, i)?
            }
        }
        2 => {
            for y in 0..ys.len() {
                for x in 0..xs.len() {
                    visit(x, y)?
                }
            }
        }
        _ => return Err(bad()),
    }
    let (offset, w, h) = offset.ok_or_else(bad)?;
    info.width = w;
    info.height = h;
    if u64::from(info.width) * u64::from(info.height) > 33_554_432 {
        return Err(bad());
    }
    let rest = bytes.get(offset..).ok_or_else(bad)?;
    let ntx = info.width.div_ceil(info.tile_x) as usize;
    let nty = info.height.div_ceil(info.tile_y) as usize;
    let ntiles = ntx.checked_mul(nty).ok_or_else(bad)?;
    let ch_meta: Vec<(usize, u32)> = info
        .channels
        .iter()
        .map(|(n, ty)| {
            let slot = match n.as_str() {
                "R" => 0,
                "G" => 1,
                "B" => 2,
                "A" => 3,
                _ => 4,
            };
            (slot, *ty)
        })
        .collect();
    if !ch_meta.iter().any(|&(slot, _)| slot < 4) {
        return Err(bad());
    }
    let bpp_sum: usize = ch_meta
        .iter()
        .map(|&(_, ty)| if ty == 1 { 2 } else { 4 })
        .sum();
    let table = rest.get(..ntiles * 8).ok_or_else(bad)?;
    let mut out = vec![[0.0f32, 0.0, 0.0, 1.0]; (info.width as usize) * (info.height as usize)];

    for (i, entry) in table.chunks_exact(8).enumerate() {
        let off =
            usize::try_from(u64::from_le_bytes(entry.try_into().unwrap())).map_err(|_| bad())?;
        if off < table_end {
            return Err(bad());
        }
        let hdr = bytes.get(off..).and_then(|b| b.get(..20)).ok_or_else(bad)?;
        let tx = i32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
        let ty = i32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
        if tx != i % ntx
            || ty != i / ntx
            || hdr[8..12] != lx.to_le_bytes()
            || hdr[12..16] != ly.to_le_bytes()
        {
            return Err(bad());
        }
        let dsz = u32::from_le_bytes(hdr[16..20].try_into().unwrap()) as usize;
        let payload = bytes.get(off + 20..off + 20 + dsz).ok_or_else(bad)?;
        let x0 = tx * info.tile_x as usize;
        let y0 = ty * info.tile_y as usize;
        let tw = (info.tile_x as usize).min(info.width as usize - x0);
        let th = (info.tile_y as usize).min(info.height as usize - y0);
        let expected = tw * th * bpp_sum;
        let decoded;
        let raw = if info.compression >= 2 && dsz < expected {
            let d = crate::zlib_decompress(payload, expected)?;
            if d.len() != expected {
                return Err(bad());
            }
            decoded = crate::exr_zip::exr_unpredict_unreorder(&d);
            &decoded[..]
        } else if dsz == expected {
            payload
        } else {
            return Err(bad());
        };
        let mut row_off = 0usize;
        for dy in 0..th {
            let dst_y = info.height as usize - 1 - (y0 + dy);
            for &(slot, pty) in &ch_meta {
                let bsz = if pty == 1 { 2 } else { 4 };
                if slot == 4 {
                    row_off += tw * bsz;
                    continue;
                }
                if pty == 0 {
                    return Err(bad());
                }
                for dx in 0..tw {
                    let s = &raw[row_off + dx * bsz..row_off + (dx + 1) * bsz];
                    let v = if pty == 1 {
                        f16_bits_to_f32(u16::from_le_bytes([s[0], s[1]]))
                    } else {
                        f32::from_le_bytes([s[0], s[1], s[2], s[3]])
                    };
                    out[dst_y * info.width as usize + x0 + dx][slot] = v;
                }
                row_off += tw * bsz;
            }
        }
    }
    Ok((info.width, info.height, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_synthetic_tiled_uncompressed_rgba_f32_exr() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0x76, 0x2F, 0x31, 0x01]);
        buf.extend_from_slice(&(2u32 | 0x200).to_le_bytes()); // v2 + tiled bit
        let attr = |b: &mut Vec<u8>, name: &str, ty: &str, val: &[u8]| {
            b.extend_from_slice(name.as_bytes());
            b.push(0);
            b.extend_from_slice(ty.as_bytes());
            b.push(0);
            b.extend_from_slice(&(val.len() as u32).to_le_bytes());
            b.extend_from_slice(val);
        };
        let mut ch = Vec::new();
        for c in ["A", "B", "G", "R"] {
            ch.extend_from_slice(c.as_bytes());
            ch.push(0);
            ch.extend_from_slice(&2u32.to_le_bytes()); // FLOAT
            ch.extend_from_slice(&[0u8; 4]);
            ch.extend_from_slice(&1u32.to_le_bytes());
            ch.extend_from_slice(&1u32.to_le_bytes());
        }
        ch.push(0);
        attr(&mut buf, "channels", "chlist", &ch);
        attr(&mut buf, "compression", "compression", &[0]);
        let mut win = [0u8; 16];
        win[8..12].copy_from_slice(&3i32.to_le_bytes()); // width=4
        win[12..16].copy_from_slice(&1i32.to_le_bytes()); // height=2
        attr(&mut buf, "dataWindow", "box2i", &win);
        let mut td = [0u8; 9];
        td[0..4].copy_from_slice(&2u32.to_le_bytes()); // tile_x=2
        td[4..8].copy_from_slice(&2u32.to_le_bytes()); // tile_y=2
        attr(&mut buf, "tiles", "tiledesc", &td);
        buf.push(0); // end header

        let tbl_pos = buf.len();
        buf.resize(tbl_pos + 2 * 8, 0);
        // 2 tiles along X (tx=0, tx=1), 1 along Y (ty=0)
        for tx in 0..2u32 {
            let off = buf.len() as u64;
            buf[tbl_pos + tx as usize * 8..tbl_pos + (tx as usize + 1) * 8]
                .copy_from_slice(&off.to_le_bytes());
            let mut tile_raw = Vec::new();
            for _dy in 0..2 {
                // alphabetical channels: A, B, G, R
                let vals = [1.0f32, tx as f32 * 0.25, 0.5, 0.75 + tx as f32 * 0.25];
                for v in vals {
                    for _dx in 0..2 {
                        tile_raw.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
            buf.extend_from_slice(&tx.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&(tile_raw.len() as u32).to_le_bytes());
            buf.extend_from_slice(&tile_raw);
        }
        let info = inspect_exr_tiled_header(&buf).unwrap();
        assert_eq!(
            (
                info.width,
                info.height,
                info.tile_x,
                info.tile_y,
                info.is_deep
            ),
            (4, 2, 2, 2, false)
        );
        let (w, h, px) = import_exr_tiled_rgba(&buf).unwrap();
        assert_eq!((w, h), (4, 2));
        assert!((px[0][0] - 0.75).abs() < 1e-6 && (px[0][2] - 0.0).abs() < 1e-6);
        assert!((px[3][0] - 1.00).abs() < 1e-6 && (px[3][2] - 0.25).abs() < 1e-6);
        // A 4x2 mip chain has two level zero tiles and one tile at each other level.
        let mode = buf.windows(9).position(|w| w == td).unwrap();
        buf[mode + 8] = 1;
        buf.splice(tbl_pos + 16..tbl_pos + 16, [0u8; 16]);
        for i in [0, 1] {
            let k = tbl_pos + i * 8;
            let old = u64::from_le_bytes(buf[k..k + 8].try_into().unwrap());
            buf[k..k + 8].copy_from_slice(&(old + 16).to_le_bytes());
        }
        for level in [1u32, 2] {
            let k = tbl_pos + 8 * (level as usize + 1);
            let off = buf.len() as u64;
            buf[k..k + 8].copy_from_slice(&off.to_le_bytes());
            let w = 4 >> level;
            for v in [0, 0, level, level, w * 16] {
                buf.extend(v.to_le_bytes())
            }
            for c in [1.0f32, 0.0, 0.25, 0.5] {
                for _ in 0..w {
                    buf.extend(c.to_le_bytes())
                }
            }
            let (mw, mh, pixels) = import_exr_tiled_level(&buf, level).unwrap();
            assert_eq!((mw, mh, pixels[0]), (w, 1, [0.5, 0.25, 0., 1.]));
        }
        assert!(import_exr_tiled_level(&buf, 3).is_err());
        assert_eq!(import_exr_tiled_rgba(&buf).unwrap().2, px);
        assert!(import_exr_tiled_levels(&buf, 1, 0).is_err());
        // Construct a non-square 5x3 RIP map and exercise both rounding modes.
        for (flag, xs, ys) in [
            (2, vec![5, 2, 1], vec![3, 1]),
            (18, vec![5, 3, 2, 1], vec![3, 2, 1]),
        ] {
            let mut rip = buf[..tbl_pos].to_vec();
            rip[mode + 8] = flag;
            let win_pos = rip.windows(16).position(|w| w == win).unwrap();
            rip[win_pos + 8] = 4;
            rip[win_pos + 12] = 2;
            rip[mode] = 8;
            rip[mode + 4] = 8;
            rip.resize(tbl_pos + xs.len() * ys.len() * 8, 0);
            for (y, &h) in ys.iter().enumerate() {
                for (x, &w) in xs.iter().enumerate() {
                    let k = tbl_pos + 8 * (y * xs.len() + x);
                    let off = rip.len() as u64;
                    rip[k..k + 8].copy_from_slice(&off.to_le_bytes());
                    for v in [0u32, 0, x as u32, y as u32, w * h * 16] {
                        rip.extend(v.to_le_bytes())
                    }
                    for _ in 0..h {
                        for c in [1., 0., y as f32, x as f32] {
                            for _ in 0..w {
                                rip.extend(c.to_le_bytes())
                            }
                        }
                    }
                }
            }
            for (y, &h) in ys.iter().enumerate() {
                for (x, &w) in xs.iter().enumerate() {
                    let (rw, rh, data) = import_exr_tiled_levels(&rip, x as u32, y as u32).unwrap();
                    assert_eq!((rw, rh), (w, h));
                    assert_eq!(data, vec![[x as f32, y as f32, 0., 1.]; (w * h) as usize]);
                }
            }
            assert!(import_exr_tiled_levels(&rip, xs.len() as u32, 0).is_err());
            assert!(import_exr_tiled_levels(&rip, 0, ys.len() as u32).is_err());
            rip[tbl_pos..tbl_pos + 8].fill(0);
            assert!(import_exr_tiled_levels(&rip, 0, 0).is_err());
        }
    }
}

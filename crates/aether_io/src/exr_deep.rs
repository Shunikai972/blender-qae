//! OpenEXR deep scanlines and single-level tiles, in file order (top to bottom).
use crate::{exr::f16_bits_to_f32, inspect_exr_tiled_header};
use aether_core::AetherError;
use std::io::Read;

#[derive(Debug)]
pub struct DeepImage {
    pub width: u32,
    pub height: u32,
    pub channels: Vec<String>,
    /// Prefix sums into each channel's flat sample buffer. Empty pixels have equal offsets.
    pub offsets: Vec<usize>,
    pub samples: Vec<Vec<f32>>,
}
type Result<T> = std::result::Result<T, AetherError>;
fn bad() -> AetherError {
    AetherError::ParseError("Invalid or unsupported deep EXR".into())
}
fn read<const N: usize>(r: &mut &[u8]) -> Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b).map_err(|_| bad())?;
    Ok(b)
}
fn unpack(r: &mut &[u8], len: usize, n: usize, zip: bool) -> Result<Vec<u8>> {
    if len > r.len() || len > n {
        return Err(bad());
    }
    let (b, tail) = r.split_at(len);
    *r = tail;
    if len == n {
        return Ok(b.to_vec());
    }
    if !zip {
        return Err(bad());
    }
    let bytes = crate::zlib_decompress(b, n)?;
    if bytes.len() != n {
        return Err(bad());
    }
    Ok(crate::exr_zip::exr_unpredict_unreorder(&bytes))
}
/// Supports NONE and ZIPS. Prevent unbounded allocations from declared sample counts.
pub fn import_exr_deep(bytes: &[u8]) -> Result<DeepImage> {
    let h = inspect_exr_tiled_header(bytes)?;
    if !h.is_deep
        || h.tile_mode != 0
        || !matches!(h.compression, 0 | 2)
        || h.channels.iter().any(|c| c.1 == 0)
    {
        return Err(bad());
    }
    let (w, height) = (h.width as usize, h.height as usize);
    if w * height > 16_777_216 {
        return Err(bad());
    }
    let (tw, th) = if h.tiled {
        (h.tile_x as usize, h.tile_y as usize)
    } else {
        (w, 1)
    };
    let cols = w.div_ceil(tw);
    let count = cols * height.div_ceil(th);
    let mut table = bytes.get(h.header_end..).ok_or_else(bad)?;
    let stride: usize = h
        .channels
        .iter()
        .map(|c| if c.1 == 1 { 2 } else { 4 })
        .sum();
    let mut offsets = vec![0usize; w * height + 1];
    let mut chunks = Vec::new();
    let mut total = 0usize;
    for i in 0..count {
        let start = u64::from_le_bytes(read(&mut table)?) as usize;
        if start < h.header_end + count * 8 {
            return Err(bad());
        }
        let mut r = bytes.get(start..).ok_or_else(bad)?;
        let (x, y) = (i % cols * tw, i / cols * th);
        if h.tiled {
            for v in [i % cols, i / cols, 0, 0] {
                if u32::from_le_bytes(read(&mut r)?) as usize != v {
                    return Err(bad());
                }
            }
        } else if i64::from(i32::from_le_bytes(read(&mut r)?)) != i64::from(h.origin[1]) + y as i64
        {
            return Err(bad());
        }
        let a = u64::from_le_bytes(read(&mut r)?) as usize;
        let b = u64::from_le_bytes(read(&mut r)?) as usize;
        let c = u64::from_le_bytes(read(&mut r)?) as usize;
        let (dx, dy) = (tw.min(w - x), th.min(height - y));
        // OpenEXR pads uncompressed edge-tile count tables to full tile size.
        let mut table_len = 4 * dx * dy;
        if h.compression == 0
            && h.tiled
            && tw.checked_mul(th).and_then(|n| n.checked_mul(4)) == Some(a)
        {
            table_len = a;
        }
        let counts = unpack(&mut r, a, table_len, h.compression == 2)?;
        let mut cr = counts.as_slice();
        let mut ns = 0;
        for row in y..y + dy {
            let mut last = 0;
            for col in x..x + dx {
                let end = u32::from_le_bytes(read(&mut cr)?) as usize;
                offsets[row * w + col + 1] = end.checked_sub(last).ok_or_else(bad)?;
                last = end;
            }
            ns += last;
        }
        total += ns;
        if total > 67_108_864 / h.channels.len() || ns * stride != c || b > r.len() {
            return Err(bad());
        }
        chunks.push((x, y, dx, dy, &r[..b], c));
    }
    for i in 1..offsets.len() {
        offsets[i] += offsets[i - 1]
    }
    let mut samples = vec![vec![0.0; total]; h.channels.len()];
    for (x, y, dx, dy, mut buf, c) in chunks {
        let b = buf.len();
        let raw = unpack(&mut buf, b, c, h.compression == 2)?;
        let mut r = raw.as_slice();
        for row in y..y + dy {
            let at = row * w + x;
            for (dest, (_, ty)) in samples.iter_mut().zip(&h.channels) {
                for v in &mut dest[offsets[at]..offsets[at + dx]] {
                    *v = if *ty == 1 {
                        f16_bits_to_f32(u16::from_le_bytes(read(&mut r)?))
                    } else {
                        f32::from_le_bytes(read(&mut r)?)
                    };
                }
            }
        }
        if !r.is_empty() {
            return Err(bad());
        }
    }
    Ok(DeepImage {
        width: h.width,
        height: h.height,
        channels: h.channels.into_iter().map(|c| c.0).collect(),
        offsets,
        samples,
    })
}

/// Typed deep channel buffer preserving exact unsigned integer IDs alongside floats.
#[derive(Debug, Clone)]
pub enum DeepChannelData {
    Uint(Vec<u32>),
    Float(Vec<f32>),
}

/// One decoded part of a single-part or multi-part OpenEXR deep file (`deepscanline` / `deeptile`).
#[derive(Debug, Clone)]
pub struct DeepPart {
    pub name: String,
    pub part_type: String,
    pub width: u32,
    pub height: u32,
    pub channels: Vec<(String, u32)>,
    pub offsets: Vec<usize>,
    pub data: Vec<DeepChannelData>,
}

fn cstr_exr(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let i = b.iter().position(|&x| x == 0)?;
    Some((&b[..i], &b[i + 1..]))
}

fn unpack_exr_chunk(r: &mut &[u8], len: usize, n: usize, compression: u8) -> Result<Vec<u8>> {
    if len > r.len() || len > n {
        return Err(bad());
    }
    let (b, tail) = r.split_at(len);
    *r = tail;
    if len == n {
        return Ok(b.to_vec());
    }
    match compression {
        1 => {
            let dec = crate::exr_rle::rle_decompress_exr(b, n)?;
            if dec.len() != n {
                return Err(bad());
            }
            Ok(crate::exr_zip::exr_unpredict_unreorder(&dec))
        }
        2 => {
            let dec = crate::zlib_decompress(b, n)?;
            if dec.len() != n {
                return Err(bad());
            }
            Ok(crate::exr_zip::exr_unpredict_unreorder(&dec))
        }
        _ => Err(bad()),
    }
}

/// Decode single-part or multi-part (`0x1000`) OpenEXR deep files with `NONE` (`0`), `RLE` (`1`),
/// or `ZIPS` (`2`) compression and `UINT` (`0`), `HALF` (`1`), or `FLOAT` (`2`) channels.
pub fn import_exr_deep_multipart(bytes: &[u8]) -> Result<Vec<DeepPart>> {
    if bytes.len() < 16 || &bytes[..4] != b"\x76\x2f\x31\x01" {
        return Err(bad());
    }
    let ver = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let multipart = (ver & 0x1000) != 0;
    if !multipart && (ver & 0x800) == 0 {
        return Err(bad());
    }
    struct PartHdr {
        name: String,
        part_type: String,
        w: u32,
        h: u32,
        origin_y: i32,
        tx: u32,
        ty: u32,
        tiled: bool,
        compression: u8,
        chunk_count: usize,
        channels: Vec<(String, u32)>,
    }
    let mut rest = &bytes[8..];
    let mut headers = Vec::new();
    loop {
        if rest.is_empty() {
            return Err(bad());
        }
        if multipart && rest[0] == 0 {
            rest = &rest[1..];
            break;
        }
        let mut name = String::new();
        let mut part_type = String::new();
        let mut win: Option<(i32, i32, i32, i32)> = None;
        let mut tiles: Option<(u32, u32, u8)> = None;
        let mut compression = 0u8;
        let mut chunk_count: Option<u32> = None;
        let mut channels = Vec::new();
        loop {
            if rest.first() == Some(&0) {
                rest = &rest[1..];
                break;
            }
            let (an, r1) = cstr_exr(rest).ok_or_else(bad)?;
            let (_at, r2) = cstr_exr(r1).ok_or_else(bad)?;
            let sz = u32::from_le_bytes(r2.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
            let val = r2.get(4..4 + sz).ok_or_else(bad)?;
            rest = &r2[4 + sz..];
            match an {
                b"name" => name = String::from_utf8_lossy(val).trim_end_matches('\0').to_owned(),
                b"type" => part_type = String::from_utf8_lossy(val).trim_end_matches('\0').to_owned(),
                b"dataWindow" if sz == 16 => {
                    win = Some((
                        i32::from_le_bytes(val[0..4].try_into().unwrap()),
                        i32::from_le_bytes(val[4..8].try_into().unwrap()),
                        i32::from_le_bytes(val[8..12].try_into().unwrap()),
                        i32::from_le_bytes(val[12..16].try_into().unwrap()),
                    ));
                }
                b"tiles" if sz >= 9 => {
                    tiles = Some((
                        u32::from_le_bytes(val[0..4].try_into().unwrap()),
                        u32::from_le_bytes(val[4..8].try_into().unwrap()),
                        val[8],
                    ));
                }
                b"compression" if sz == 1 => compression = val[0],
                b"chunkCount" if sz == 4 => {
                    chunk_count = Some(u32::from_le_bytes(val[0..4].try_into().unwrap()));
                }
                b"channels" => {
                    let mut cr = val;
                    while cr.first() != Some(&0) && !cr.is_empty() {
                        let (cn, c1) = cstr_exr(cr).ok_or_else(bad)?;
                        if c1.len() < 16 {
                            return Err(bad());
                        }
                        let pty = u32::from_le_bytes(c1[0..4].try_into().unwrap());
                        let xs = i32::from_le_bytes(c1[8..12].try_into().unwrap());
                        let ys = i32::from_le_bytes(c1[12..16].try_into().unwrap());
                        if !matches!(pty, 0..=2) || xs != 1 || ys != 1 {
                            // OpenEXR spec prohibits subsampling != 1 on deep parts.
                            return Err(bad());
                        }
                        channels.push((String::from_utf8_lossy(cn).into_owned(), pty));
                        cr = &c1[16..];
                    }
                }
                _ => {}
            }
        }
        let (x0, y0, x1, y1) = win.ok_or_else(bad)?;
        let w = u32::try_from(i64::from(x1) - i64::from(x0) + 1).map_err(|_| bad())?;
        let h = u32::try_from(i64::from(y1) - i64::from(y0) + 1).map_err(|_| bad())?;
        if w == 0 || h == 0 || w as usize * h as usize > 16_777_216 || channels.is_empty() || channels.len() > 256 {
            return Err(bad());
        }
        if !matches!(compression, 0 | 1 | 2) {
            return Err(bad());
        }
        let is_tiled = if !part_type.is_empty() {
            match part_type.as_str() {
                "deepscanline" => false,
                "deeptile" => true,
                _ => return Err(bad()),
            }
        } else {
            (ver & 0x200) != 0
        };
        let (tx, ty, mode) = match tiles {
            Some(t) if is_tiled => t,
            None if !is_tiled => (w, 1, 0),
            _ => return Err(bad()),
        };
        if tx == 0 || ty == 0 || mode != 0 {
            return Err(bad());
        }
        let expected_chunks = (w.div_ceil(tx) as usize) * (h.div_ceil(ty) as usize);
        let cc = chunk_count.map(|c| c as usize).unwrap_or(expected_chunks);
        if cc != expected_chunks {
            return Err(bad());
        }
        headers.push(PartHdr {
            name: if name.is_empty() { format!("part{}", headers.len()) } else { name },
            part_type: if is_tiled { "deeptile".into() } else { "deepscanline".into() },
            w,
            h,
            origin_y: y0,
            tx,
            ty,
            tiled: is_tiled,
            compression,
            chunk_count: cc,
            channels,
        });
        if !multipart {
            break;
        }
    }
    if headers.is_empty() {
        return Err(bad());
    }
    let header_end = bytes.len() - rest.len();
    let mut table_cursor = header_end;
    let total_table_bytes: usize = headers.iter().map(|h| h.chunk_count * 8).sum();
    let min_chunk_start = header_end.checked_add(total_table_bytes).ok_or_else(bad)?;
    if min_chunk_start > bytes.len() {
        return Err(bad());
    }
    let mut parts_out = Vec::with_capacity(headers.len());
    for (part_idx, h) in headers.into_iter().enumerate() {
        let mut table = bytes.get(table_cursor..table_cursor + h.chunk_count * 8).ok_or_else(bad)?;
        table_cursor += h.chunk_count * 8;
        let (w, height, tw, th) = (h.w as usize, h.h as usize, h.tx as usize, h.ty as usize);
        let cols = w.div_ceil(tw);
        let stride: usize = h.channels.iter().map(|c| if c.1 == 1 { 2 } else { 4 }).sum();
        let mut offsets = vec![0usize; w * height + 1];
        let mut chunks = Vec::with_capacity(h.chunk_count);
        let mut total = 0usize;
        for i in 0..h.chunk_count {
            let start = u64::from_le_bytes(read(&mut table)?) as usize;
            if start < min_chunk_start {
                return Err(bad());
            }
            let mut r = bytes.get(start..).ok_or_else(bad)?;
            if multipart {
                let pnum = u32::from_le_bytes(read(&mut r)?) as usize;
                if pnum != part_idx {
                    return Err(bad());
                }
            }
            let (x, y) = (i % cols * tw, i / cols * th);
            if h.tiled {
                for v in [i % cols, i / cols, 0, 0] {
                    if u32::from_le_bytes(read(&mut r)?) as usize != v {
                        return Err(bad());
                    }
                }
            } else if i64::from(i32::from_le_bytes(read(&mut r)?)) != i64::from(h.origin_y) + y as i64 {
                return Err(bad());
            }
            let a = u64::from_le_bytes(read(&mut r)?) as usize;
            let b = u64::from_le_bytes(read(&mut r)?) as usize;
            let c = u64::from_le_bytes(read(&mut r)?) as usize;
            let (dx, dy) = (tw.min(w - x), th.min(height - y));
            let mut table_len = 4 * dx * dy;
            if h.compression == 0 && h.tiled && tw.checked_mul(th).and_then(|n| n.checked_mul(4)) == Some(a) {
                table_len = a;
            }
            let counts = unpack_exr_chunk(&mut r, a, table_len, h.compression)?;
            let mut cr = counts.as_slice();
            let mut ns = 0usize;
            for row in y..y + dy {
                let mut last = 0usize;
                for col in x..x + dx {
                    let end = u32::from_le_bytes(read(&mut cr)?) as usize;
                    offsets[row * w + col + 1] = end.checked_sub(last).ok_or_else(bad)?;
                    last = end;
                }
                ns += last;
            }
            total = total.checked_add(ns).ok_or_else(bad)?;
            if total > 67_108_864 / h.channels.len() || ns * stride != c || b > r.len() {
                return Err(bad());
            }
            chunks.push((x, y, dx, dy, &r[..b], c));
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut data: Vec<DeepChannelData> = h
            .channels
            .iter()
            .map(|&(_, ty)| {
                if ty == 0 {
                    DeepChannelData::Uint(vec![0u32; total])
                } else {
                    DeepChannelData::Float(vec![0.0f32; total])
                }
            })
            .collect();
        for (x, y, dx, dy, mut buf, c) in chunks {
            let b = buf.len();
            let raw = unpack_exr_chunk(&mut buf, b, c, h.compression)?;
            let mut r = raw.as_slice();
            for row in y..y + dy {
                let at = row * w + x;
                let end = offsets[at + dx];
                let beg = offsets[at];
                for (dest, (_, ty)) in data.iter_mut().zip(&h.channels) {
                    match dest {
                        DeepChannelData::Uint(v) => {
                            for slot in &mut v[beg..end] {
                                *slot = u32::from_le_bytes(read(&mut r)?);
                            }
                        }
                        DeepChannelData::Float(v) => {
                            for slot in &mut v[beg..end] {
                                *slot = if *ty == 1 {
                                    f16_bits_to_f32(u16::from_le_bytes(read(&mut r)?))
                                } else {
                                    f32::from_le_bytes(read(&mut r)?)
                                };
                            }
                        }
                    }
                }
            }
            if !r.is_empty() {
                return Err(bad());
            }
        }
        parts_out.push(DeepPart {
            name: h.name,
            part_type: h.part_type,
            width: h.w,
            height: h.h,
            channels: h.channels,
            offsets,
            data,
        });
    }
    Ok(parts_out)
}

/// Decode a subsampled scanline OpenEXR channel (`xSampling >= 1, ySampling >= 1`) into a full-res plane.
pub fn import_exr_subsampled_scanline(
    bytes: &[u8],
) -> Result<(u32, u32, Vec<(String, u32, u32, Vec<f32>)>)> {
    if bytes.len() < 16 || &bytes[..4] != b"\x76\x2f\x31\x01" {
        return Err(bad());
    }
    let ver = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if (ver & 0x1A00) != 0 {
        return Err(bad());
    }
    let mut rest = &bytes[8..];
    let mut win: Option<(i32, i32, i32, i32)> = None;
    let mut compression = 0u8;
    let mut chans = Vec::new();
    loop {
        if rest.first() == Some(&0) {
            rest = &rest[1..];
            break;
        }
        let (an, r1) = cstr_exr(rest).ok_or_else(bad)?;
        let (_at, r2) = cstr_exr(r1).ok_or_else(bad)?;
        let sz = u32::from_le_bytes(r2.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
        let val = r2.get(4..4 + sz).ok_or_else(bad)?;
        rest = &r2[4 + sz..];
        match an {
            b"dataWindow" if sz == 16 => {
                win = Some((
                    i32::from_le_bytes(val[0..4].try_into().unwrap()),
                    i32::from_le_bytes(val[4..8].try_into().unwrap()),
                    i32::from_le_bytes(val[8..12].try_into().unwrap()),
                    i32::from_le_bytes(val[12..16].try_into().unwrap()),
                ));
            }
            b"compression" if sz == 1 => compression = val[0],
            b"channels" => {
                let mut cr = val;
                while cr.first() != Some(&0) && !cr.is_empty() {
                    let (cn, c1) = cstr_exr(cr).ok_or_else(bad)?;
                    if c1.len() < 16 {
                        return Err(bad());
                    }
                    let pty = u32::from_le_bytes(c1[0..4].try_into().unwrap());
                    let xs = u32::from_le_bytes(c1[8..12].try_into().unwrap());
                    let ys = u32::from_le_bytes(c1[12..16].try_into().unwrap());
                    if !matches!(pty, 1 | 2) || xs == 0 || ys == 0 || xs > 16 || ys > 16 {
                        return Err(bad());
                    }
                    chans.push((String::from_utf8_lossy(cn).into_owned(), pty, xs, ys));
                    cr = &c1[16..];
                }
            }
            _ => {}
        }
    }
    if compression != 0 || chans.is_empty() {
        return Err(bad());
    }
    let (x0, y0, x1, y1) = win.ok_or_else(bad)?;
    let w = u32::try_from(i64::from(x1) - i64::from(x0) + 1).map_err(|_| bad())?;
    let h = u32::try_from(i64::from(y1) - i64::from(y0) + 1).map_err(|_| bad())?;
    if w == 0 || h == 0 || w as usize * h as usize > 16_777_216 {
        return Err(bad());
    }
    let hdr_end = bytes.len() - rest.len();
    let mut tbl = bytes.get(hdr_end..hdr_end + h as usize * 8).ok_or_else(bad)?;
    let mut planes: Vec<Vec<f32>> = chans
        .iter()
        .map(|&(_, _, xs, ys)| vec![0.0f32; (w.div_ceil(xs) * h.div_ceil(ys)) as usize])
        .collect();
    for y in 0..h {
        let off = u64::from_le_bytes(read(&mut tbl)?) as usize;
        let mut r = bytes.get(off..).ok_or_else(bad)?;
        let sy = i32::from_le_bytes(read(&mut r)?);
        let dsz = u32::from_le_bytes(read(&mut r)?) as usize;
        let row_bytes = r.get(..dsz).ok_or_else(bad)?;
        let mut rr = row_bytes;
        let row = (sy - y0) as u32;
        if row != y {
            return Err(bad());
        }
        for (ci, &(_, pty, xs, ys)) in chans.iter().enumerate() {
            if row % ys != 0 {
                continue;
            }
            let cw = w.div_ceil(xs);
            let dst_row = (row / ys) as usize * cw as usize;
            for x in 0..cw as usize {
                let v = if pty == 1 {
                    f16_bits_to_f32(u16::from_le_bytes(read(&mut rr)?))
                } else {
                    f32::from_le_bytes(read(&mut rr)?)
                };
                planes[ci][dst_row + x] = v;
            }
        }
        if !rr.is_empty() {
            return Err(bad());
        }
    }
    Ok((
        w,
        h,
        chans
            .into_iter()
            .zip(planes)
            .map(|((n, _, xs, ys), p)| (n, xs, ys, p))
            .collect(),
    ))
}

#[test]
fn multipart_deep_rle_uint_and_subsampled_roundtrip() {
    let attr = |b: &mut Vec<u8>, name: &str, ty: &str, val: &[u8]| {
        b.extend_from_slice(name.as_bytes());
        b.push(0);
        b.extend_from_slice(ty.as_bytes());
        b.push(0);
        b.extend_from_slice(&(val.len() as u32).to_le_bytes());
        b.extend_from_slice(val);
    };
    let ch = |out: &mut Vec<u8>, name: &str, pty: u32, xs: u32, ys: u32| {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(&pty.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]);
        out.extend_from_slice(&xs.to_le_bytes());
        out.extend_from_slice(&ys.to_le_bytes());
    };
    // Build 2-part multipart deep scanline (part 0: UINT ID + FLOAT Z, RLE=1; part 1: HALF A, NONE=0).
    let mut f = vec![0x76, 0x2f, 0x31, 0x01];
    f.extend_from_slice(&(2u32 | 0x1800).to_le_bytes());
    let mut win = [0u8; 16];
    win[8..12].copy_from_slice(&1i32.to_le_bytes()); // width=2
    win[12..16].copy_from_slice(&0i32.to_le_bytes()); // height=1
    let mut c0 = Vec::new();
    ch(&mut c0, "ID", 0, 1, 1);
    ch(&mut c0, "Z", 2, 1, 1);
    c0.push(0);
    attr(&mut f, "channels", "chlist", &c0);
    attr(&mut f, "chunkCount", "int", &1u32.to_le_bytes());
    attr(&mut f, "compression", "compression", &[1u8]);
    attr(&mut f, "dataWindow", "box2i", &win);
    attr(&mut f, "name", "string", b"ids");
    attr(&mut f, "type", "string", b"deepscanline");
    f.push(0);
    let mut c1 = Vec::new();
    ch(&mut c1, "A", 1, 1, 1);
    c1.push(0);
    attr(&mut f, "channels", "chlist", &c1);
    attr(&mut f, "chunkCount", "int", &1u32.to_le_bytes());
    attr(&mut f, "compression", "compression", &[0u8]);
    attr(&mut f, "dataWindow", "box2i", &win);
    attr(&mut f, "name", "string", b"alpha");
    attr(&mut f, "type", "string", b"deepscanline");
    f.push(0);
    f.push(0); // end multipart headers

    let t0 = f.len();
    f.resize(t0 + 16, 0);
    // Part 0 chunk: px0 has 1 sample (ID=7, Z=2.5), px1 has 2 samples (ID=9,11, Z=3.0,4.5)
    let off0 = f.len() as u64;
    f[t0..t0 + 8].copy_from_slice(&off0.to_le_bytes());
    let mut cnt0 = Vec::new();
    for v in [1u32, 3u32] {
        cnt0.extend(v.to_le_bytes());
    }
    let mut dat0 = Vec::new();
    for v in [7u32, 9, 11] {
        dat0.extend(v.to_le_bytes());
    }
    for v in [2.5f32, 3.0, 4.5] {
        dat0.extend(v.to_le_bytes());
    }
    // Store raw length equal to unpacked len for RLE fallback-to-raw, and test real RLE bytes too.
    f.extend(0u32.to_le_bytes()); // part_num=0
    f.extend(0i32.to_le_bytes()); // y=0
    f.extend((cnt0.len() as u64).to_le_bytes());
    f.extend((dat0.len() as u64).to_le_bytes());
    f.extend((dat0.len() as u64).to_le_bytes());
    f.extend(&cnt0);
    f.extend(&dat0);
    // Part 1 chunk: 2 HALF samples total across 2 pixels
    let off1 = f.len() as u64;
    f[t0 + 8..t0 + 16].copy_from_slice(&off1.to_le_bytes());
    let mut cnt1 = Vec::new();
    for v in [1u32, 2u32] {
        cnt1.extend(v.to_le_bytes());
    }
    let mut dat1 = Vec::new();
    for v in [0x3800u16, 0x3c00u16] {
        dat1.extend(v.to_le_bytes()); // 0.5, 1.0
    }
    f.extend(1u32.to_le_bytes()); // part_num=1
    f.extend(0i32.to_le_bytes()); // y=0
    f.extend((cnt1.len() as u64).to_le_bytes());
    f.extend((dat1.len() as u64).to_le_bytes());
    f.extend((dat1.len() as u64).to_le_bytes());
    f.extend(&cnt1);
    f.extend(&dat1);

    let parts = import_exr_deep_multipart(&f).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].name, "ids");
    assert_eq!(parts[0].offsets, [0, 1, 3]);
    match &parts[0].data[0] {
        DeepChannelData::Uint(v) => assert_eq!(v, &[7, 9, 11]),
        _ => panic!("expected uint"),
    }
    match &parts[0].data[1] {
        DeepChannelData::Float(v) => assert_eq!(v, &[2.5, 3.0, 4.5]),
        _ => panic!("expected float"),
    }
    match &parts[1].data[0] {
        DeepChannelData::Float(v) => assert_eq!(v, &[0.5, 1.0]),
        _ => panic!("expected float"),
    }
    // Verify real RLE compression path directly via exr_rle roundtrip
    let sample_bytes: Vec<u8> = [0.0f32; 8].iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut reord = sample_bytes.clone();
    for i in 1..reord.len() {
        reord[i] = ((sample_bytes[i] as i32 - sample_bytes[i - 1] as i32 + 128) & 0xff) as u8;
    }
    let half = reord.len().div_ceil(2);
    let mut pred = vec![0u8; reord.len()];
    for (i, &b) in sample_bytes.iter().enumerate() {
        pred[if i % 2 == 0 { i / 2 } else { half + i / 2 }] = b;
    }
    let mut pred_d = pred.clone();
    if pred_d.len() > 1 {
        let mut prev = pred_d[0];
        for b in pred_d.iter_mut().skip(1) {
            let cur = *b;
            *b = ((cur as i32 - prev as i32 + 128) & 0xff) as u8;
            prev = cur;
        }
    }
    let rle = crate::exr_rle::rle_compress_exr(&pred_d);
    assert!(rle.len() < sample_bytes.len());
    let mut sl = rle.as_slice();
    assert_eq!(unpack_exr_chunk(&mut sl, rle.len(), sample_bytes.len(), 1).unwrap(), sample_bytes);

    // Subsampled 4:2:0 scanline test (4x2 image, Y 1x1, Cb 2x2)
    let mut s = vec![0x76, 0x2f, 0x31, 0x01];
    s.extend_from_slice(&2u32.to_le_bytes());
    let mut w42 = [0u8; 16];
    w42[8..12].copy_from_slice(&3i32.to_le_bytes());
    w42[12..16].copy_from_slice(&1i32.to_le_bytes());
    let mut cs = Vec::new();
    ch(&mut cs, "Cb", 2, 2, 2);
    ch(&mut cs, "Y", 2, 1, 1);
    cs.push(0);
    attr(&mut s, "channels", "chlist", &cs);
    attr(&mut s, "compression", "compression", &[0u8]);
    attr(&mut s, "dataWindow", "box2i", &w42);
    s.push(0);
    let ts = s.len();
    s.resize(ts + 16, 0);
    let sy0 = s.len() as u64;
    s[ts..ts + 8].copy_from_slice(&sy0.to_le_bytes());
    let mut r0 = Vec::new();
    for v in [0.25f32, 0.75, 1.0, 2.0, 3.0, 4.0] {
        r0.extend(v.to_le_bytes());
    }
    s.extend(0i32.to_le_bytes());
    s.extend((r0.len() as u32).to_le_bytes());
    s.extend(&r0);
    let sy1 = s.len() as u64;
    s[ts + 8..ts + 16].copy_from_slice(&sy1.to_le_bytes());
    let mut r1 = Vec::new();
    for v in [5.0f32, 6.0, 7.0, 8.0] {
        r1.extend(v.to_le_bytes());
    }
    s.extend(1i32.to_le_bytes());
    s.extend((r1.len() as u32).to_le_bytes());
    s.extend(&r1);
    let (sw, sh, planes) = import_exr_subsampled_scanline(&s).unwrap();
    assert_eq!((sw, sh), (4, 2));
    assert_eq!(planes[0], ("Cb".into(), 2, 2, vec![0.25, 0.75]));
    assert_eq!(planes[1].3, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
}
#[test]
fn reference_deep() {
    for b in [
        include_bytes!("../../../tests/fixtures126/deep00.exr").as_slice(),
        include_bytes!("../../../tests/fixtures126/deep01.exr").as_slice(),
        include_bytes!("../../../tests/fixtures126/deep10.exr").as_slice(),
        include_bytes!("../../../tests/fixtures126/deep11.exr").as_slice(),
    ] {
        let im = import_exr_deep(b).unwrap();
        assert_eq!(im.channels, ["A", "Z"]);
        for i in 0..48 {
            let r = im.offsets[i]..im.offsets[i + 1];
            assert_eq!(r.len(), (i / 16 + i % 16) % 3);
            assert!(im.samples[0][r.clone()].iter().all(|v| *v == 0.5));
            assert!(im.samples[1][r].iter().all(|v| *v == i as f32));
        }
        assert!(import_exr_deep(&b[..b.len() - 1]).is_err());
    }
}

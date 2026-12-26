#![forbid(unsafe_code)]
//! Hardened pure-Rust bidirectional image codecs for formats natively supported by Blender 5.2.2 LTS:
//! - **TARGA (`.tga`)**: uncompressed (`type = 2`) and RLE (`type = 10`) 24-bit BGR / 32-bit BGRA,
//!   both bottom-up and top-down origins (and right-to-left horizontal flip on decode).
//! - **BMP (`.bmp`)**: uncompressed 24-bit BGR / 32-bit BGRA `BITMAPINFOHEADER` (`BI_RGB = 0`,
//!   plus 32-bit `BI_BITFIELDS = 3` decode), bottom-up and top-down heights.
//! - **Radiance HDR (`.hdr`)**: RGBE uncompressed and Ward adaptive scanline RLE (`-Y h +X w` encode;
//!   all four `±Y`/`±X` orientations on decode), matching Blender's `HDR` export/import.
//! - **PNG (`.png`)**: 8/16-bit RGB and RGBA encode (adaptive filters, Adam7 option at 16 bits
//!   + shared pure-Rust RFC 1950/1951 LZ77 zlib), and 8/16-bit Gray/RGB/GA/RGBA or indexed 8-bit decode with
//!   full CRC32 checks and all 5 RFC 2083 scanline unfilters (`None`, `Sub`, `Up`, `Average`, `Paeth`).
//!
//! Existing `dpx_rgb10.rs` (DPX RGB10) and `exr*.rs` (OpenEXR) are intentionally not duplicated here.
//! Lossy/entropy-heavy formats (`AVIF`, `JPEG2000`, `WebP`, `JPEG`) and `CINEON`/`IRIS`/`FFMPEG`
//! remain out of scope without external codecs/dependencies.

use aether_core::AetherError;

const MAX_IMAGE_DIM: u32 = 16_384;
const MAX_IMAGE_PIXELS: usize = 64 * 1024 * 1024;
const MAX_PNG_DECOMPRESSED: usize = 256 * 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Top-to-bottom 8-bit RGBA image buffer (`len == width * height * 4`).
/// When `has_alpha == false`, alpha bytes are opaque (`255`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image8 {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub rgba: Vec<u8>,
}

impl Image8 {
    pub fn new(width: u32, height: u32, has_alpha: bool, rgba: Vec<u8>) -> Result<Self, AetherError> {
        let n = checked_pixel_count(width, height)?;
        let expected = n
            .checked_mul(4)
            .ok_or_else(|| AetherError::InvalidInput("image byte size overflow".into()))?;
        if rgba.len() != expected {
            return Err(AetherError::InvalidInput(format!(
                "image RGBA buffer mismatch: got {}, expected {}",
                rgba.len(),
                expected
            )));
        }
        Ok(Self { width, height, has_alpha, rgba })
    }

    pub fn from_rgb(width: u32, height: u32, rgb: &[u8]) -> Result<Self, AetherError> {
        let n = checked_pixel_count(width, height)?;
        let expected = n
            .checked_mul(3)
            .ok_or_else(|| AetherError::InvalidInput("image RGB size overflow".into()))?;
        if rgb.len() != expected {
            return Err(AetherError::InvalidInput("image RGB buffer mismatch".into()));
        }
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(n.checked_mul(4).ok_or_else(|| AetherError::InvalidInput("image size overflow".into()))?)
            .map_err(|_| AetherError::InvalidInput("image allocation failed".into()))?;
        for px in rgb.chunks_exact(3) {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        Ok(Self { width, height, has_alpha: false, rgba })
    }

    pub fn to_rgb(&self) -> Result<Vec<u8>, AetherError> {
        let n = checked_pixel_count(self.width, self.height)?;
        if self.rgba.len() != n.checked_mul(4).ok_or_else(|| AetherError::InvalidInput("image size overflow".into()))? {
            return Err(AetherError::InvalidInput("image RGBA buffer mismatch".into()));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(n.checked_mul(3).ok_or_else(|| AetherError::InvalidInput("image size overflow".into()))?)
            .map_err(|_| AetherError::InvalidInput("image allocation failed".into()))?;
        for px in self.rgba.chunks_exact(4) {
            out.extend_from_slice(&px[..3]);
        }
        Ok(out)
    }
}

/// Top-to-bottom linear float32 RGB image buffer (`len == width * height`).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageF32 {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[f32; 3]>,
}

impl ImageF32 {
    pub fn new(width: u32, height: u32, rgb: Vec<[f32; 3]>) -> Result<Self, AetherError> {
        let n = checked_pixel_count(width, height)?;
        if rgb.len() != n {
            return Err(AetherError::InvalidInput(format!(
                "HDR pixel buffer mismatch: got {}, expected {}",
                rgb.len(),
                n
            )));
        }
        if rgb.iter().flatten().any(|v| !v.is_finite()) {
            return Err(AetherError::InvalidInput("HDR image contains non-finite pixel".into()));
        }
        Ok(Self { width, height, rgb })
    }
}

fn checked_pixel_count(width: u32, height: u32) -> Result<usize, AetherError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err(AetherError::InvalidInput(format!(
            "invalid image dimensions {width}x{height}"
        )));
    }
    let n = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| AetherError::InvalidInput("image dimension overflow".into()))?;
    if n > MAX_IMAGE_PIXELS {
        return Err(AetherError::InvalidInput("image pixel count exceeds limit".into()));
    }
    Ok(n)
}

fn alloc_rgba(n: usize) -> Result<Vec<u8>, AetherError> {
    let bytes = n
        .checked_mul(4)
        .ok_or_else(|| AetherError::ParseError("image byte size overflow".into()))?;
    let mut buf = Vec::new();
    buf.try_reserve_exact(bytes)
        .map_err(|_| AetherError::ParseError("image buffer allocation failed".into()))?;
    buf.resize(bytes, 0);
    Ok(buf)
}

fn validate_img8(img: &Image8) -> Result<usize, AetherError> {
    let n = checked_pixel_count(img.width, img.height)?;
    let bytes = n
        .checked_mul(4)
        .ok_or_else(|| AetherError::InvalidInput("image byte size overflow".into()))?;
    if img.rgba.len() != bytes {
        return Err(AetherError::InvalidInput("image RGBA buffer mismatch".into()));
    }
    Ok(n)
}

// ---------------------------------------------------------------------------
// TARGA (.tga) — uncompressed (type 2) and RLE (type 10), 24/32-bit
// ---------------------------------------------------------------------------

fn tga_header(img: &Image8, image_type: u8, top_down: bool) -> [u8; 18] {
    let mut h = [0u8; 18];
    h[2] = image_type;
    h[12..14].copy_from_slice(&(img.width as u16).to_le_bytes());
    h[14..16].copy_from_slice(&(img.height as u16).to_le_bytes());
    h[16] = if img.has_alpha { 32 } else { 24 };
    h[17] = (if top_down { 0x20 } else { 0x00 }) | (if img.has_alpha { 0x08 } else { 0x00 });
    h
}

fn write_tga_pixel(out: &mut Vec<u8>, rgba: &[u8], has_alpha: bool) {
    out.push(rgba[2]);
    out.push(rgba[1]);
    out.push(rgba[0]);
    if has_alpha {
        out.push(rgba[3]);
    }
}

/// Encode an 8-bit RGB/RGBA image as uncompressed TARGA (`image_type = 2`, 24 or 32 bpp).
pub fn encode_tga_raw(img: &Image8, top_down: bool) -> Result<Vec<u8>, AetherError> {
    let n = validate_img8(img)?;
    if img.width > u16::MAX as u32 || img.height > u16::MAX as u32 {
        return Err(AetherError::InvalidInput("TGA dimensions exceed u16".into()));
    }
    let bpp = if img.has_alpha { 4usize } else { 3usize };
    let mut out = Vec::with_capacity(18 + n * bpp);
    out.extend_from_slice(&tga_header(img, 2, top_down));
    let w = img.width as usize;
    let h = img.height as usize;
    for dy in 0..h {
        let sy = if top_down { dy } else { h - 1 - dy };
        let row = &img.rgba[sy * w * 4..(sy + 1) * w * 4];
        for px in row.chunks_exact(4) {
            write_tga_pixel(&mut out, px, img.has_alpha);
        }
    }
    Ok(out)
}

/// Encode an 8-bit RGB/RGBA image as RLE-compressed TARGA (`image_type = 10`, 24 or 32 bpp).
/// Packets never span across scanline boundaries per TGA 2.0 specification.
pub fn encode_tga_rle(img: &Image8, top_down: bool) -> Result<Vec<u8>, AetherError> {
    let n = validate_img8(img)?;
    if img.width > u16::MAX as u32 || img.height > u16::MAX as u32 {
        return Err(AetherError::InvalidInput("TGA dimensions exceed u16".into()));
    }
    let bpp = if img.has_alpha { 4usize } else { 3usize };
    let mut out = Vec::with_capacity(18 + n * bpp / 2);
    out.extend_from_slice(&tga_header(img, 10, top_down));
    let w = img.width as usize;
    let h = img.height as usize;
    let px_eq = |a: &[u8], b: &[u8]| -> bool {
        a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && (!img.has_alpha || a[3] == b[3])
    };
    for dy in 0..h {
        let sy = if top_down { dy } else { h - 1 - dy };
        let row = &img.rgba[sy * w * 4..(sy + 1) * w * 4];
        let mut x = 0usize;
        while x < w {
            let cur = &row[x * 4..x * 4 + 4];
            let mut run = 1usize;
            while x + run < w && run < 128 && px_eq(cur, &row[(x + run) * 4..(x + run) * 4 + 4]) {
                run += 1;
            }
            if run >= 2 {
                out.push(0x80 | (run as u8 - 1));
                write_tga_pixel(&mut out, cur, img.has_alpha);
                x += run;
            } else {
                let mut lit = 1usize;
                while x + lit < w && lit < 128 {
                    let a = &row[(x + lit - 1) * 4..(x + lit - 1) * 4 + 4];
                    let b = &row[(x + lit) * 4..(x + lit) * 4 + 4];
                    if px_eq(a, b) {
                        lit -= 1;
                        break;
                    }
                    lit += 1;
                }
                let lit = lit.max(1);
                out.push(lit as u8 - 1);
                for k in 0..lit {
                    write_tga_pixel(&mut out, &row[(x + k) * 4..(x + k) * 4 + 4], img.has_alpha);
                }
                x += lit;
            }
        }
    }
    Ok(out)
}

/// Decode uncompressed (`type = 2`/`3`) or RLE (`type = 10`/`11`) TARGA bytes into top-to-bottom RGBA8.
pub fn decode_tga(bytes: &[u8]) -> Result<Image8, AetherError> {
    if bytes.len() < 18 {
        return Err(AetherError::ParseError("truncated TGA header".into()));
    }
    let id_len = bytes[0] as usize;
    let color_map_type = bytes[1];
    let image_type = bytes[2];
    if color_map_type != 0 {
        return Err(AetherError::ParseError("unsupported colormapped TGA".into()));
    }
    if image_type != 2 && image_type != 3 && image_type != 10 && image_type != 11 {
        return Err(AetherError::ParseError(format!("unsupported TGA image_type {image_type}")));
    }
    let width = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    let height = u16::from_le_bytes([bytes[14], bytes[15]]) as u32;
    let bpp = bytes[16];
    let desc = bytes[17];
    let grayscale = image_type == 3 || image_type == 11;
    let valid_bpp = if grayscale {
        bpp == 8 || bpp == 16
    } else {
        bpp == 16 || bpp == 24 || bpp == 32
    };
    if !valid_bpp {
        return Err(AetherError::ParseError(format!("unsupported TGA bpp {bpp}")));
    }
    if (desc & 0xC0) != 0 {
        return Err(AetherError::ParseError("unsupported interlaced TGA".into()));
    }
    let n = checked_pixel_count(width, height)?;
    let bytes_per_px = (bpp / 8) as usize;
    let has_alpha = bpp == 32 || (grayscale && bpp == 16);
    let top_down = (desc & 0x20) != 0;
    let right_to_left = (desc & 0x10) != 0;
    let mut pos = 18usize
        .checked_add(id_len)
        .ok_or_else(|| AetherError::ParseError("TGA offset overflow".into()))?;
    if pos > bytes.len() {
        return Err(AetherError::ParseError("truncated TGA ID field".into()));
    }

    let read_pixel = |p: &[u8]| -> [u8; 4] {
        if grayscale {
            let gray = p[0];
            [gray, gray, gray, if bpp == 16 { p[1] } else { 255 }]
        } else if bytes_per_px == 2 {
            let v = u16::from_le_bytes([p[0], p[1]]);
            let expand = |c: u16| ((c << 3) | (c >> 2)) as u8;
            [expand((v >> 10) & 0x1F), expand((v >> 5) & 0x1F), expand(v & 0x1F), 255]
        } else {
            [p[2], p[1], p[0], if has_alpha { p[3] } else { 255 }]
        }
    };

    let mut raw_px = alloc_rgba(n)?;
    if image_type == 2 || image_type == 3 {
        let need = n
            .checked_mul(bytes_per_px)
            .ok_or_else(|| AetherError::ParseError("TGA payload overflow".into()))?;
        let end = pos
            .checked_add(need)
            .ok_or_else(|| AetherError::ParseError("TGA offset overflow".into()))?;
        if end > bytes.len() {
            return Err(AetherError::ParseError("truncated uncompressed TGA payload".into()));
        }
        for i in 0..n {
            let p = &bytes[pos + i * bytes_per_px..pos + (i + 1) * bytes_per_px];
            raw_px[i * 4..i * 4 + 4].copy_from_slice(&read_pixel(p));
        }
    } else {
        let mut out_i = 0usize;
        while out_i < n {
            if pos >= bytes.len() {
                return Err(AetherError::ParseError("truncated TGA RLE packet header".into()));
            }
            let pkt = bytes[pos];
            pos += 1;
            let count = (pkt & 0x7F) as usize + 1;
            if out_i + count > n {
                return Err(AetherError::ParseError("TGA RLE packet exceeds pixel count".into()));
            }
            if (pkt & 0x80) != 0 {
                let end = pos
                    .checked_add(bytes_per_px)
                    .ok_or_else(|| AetherError::ParseError("TGA RLE offset overflow".into()))?;
                if end > bytes.len() {
                    return Err(AetherError::ParseError("truncated TGA RLE run pixel".into()));
                }
                let p = &bytes[pos..end];
                pos = end;
                let px = read_pixel(p);
                for _ in 0..count {
                    raw_px[out_i * 4..out_i * 4 + 4].copy_from_slice(&px);
                    out_i += 1;
                }
            } else {
                let need = count
                    .checked_mul(bytes_per_px)
                    .ok_or_else(|| AetherError::ParseError("TGA RLE literal overflow".into()))?;
                let end = pos
                    .checked_add(need)
                    .ok_or_else(|| AetherError::ParseError("TGA RLE offset overflow".into()))?;
                if end > bytes.len() {
                    return Err(AetherError::ParseError("truncated TGA RLE literal run".into()));
                }
                for k in 0..count {
                    let p = &bytes[pos + k * bytes_per_px..pos + (k + 1) * bytes_per_px];
                    raw_px[out_i * 4..out_i * 4 + 4].copy_from_slice(&read_pixel(p));
                    out_i += 1;
                }
                pos = end;
            }
        }
    }

    let w = width as usize;
    let h = height as usize;
    let rgba = if top_down && !right_to_left {
        raw_px
    } else {
        let mut out = alloc_rgba(n)?;
        for dy in 0..h {
            let sy = if top_down { dy } else { h - 1 - dy };
            for dx in 0..w {
                let sx = if right_to_left { w - 1 - dx } else { dx };
                let src = (sy * w + sx) * 4;
                let dst = (dy * w + dx) * 4;
                out[dst..dst + 4].copy_from_slice(&raw_px[src..src + 4]);
            }
        }
        out
    };
    Ok(Image8 { width, height, has_alpha, rgba })
}

// ---------------------------------------------------------------------------
// BMP (.bmp) — uncompressed 24/32-bit BITMAPINFOHEADER (BI_RGB & 32b BI_BITFIELDS)
// ---------------------------------------------------------------------------

/// Encode an 8-bit RGB/RGBA image as a bottom-up `BITMAPINFOHEADER` BMP (`BI_RGB = 0`, 24 or 32 bpp).
pub fn encode_bmp(img: &Image8) -> Result<Vec<u8>, AetherError> {
    let _ = validate_img8(img)?;
    if img.width > i32::MAX as u32 || img.height > i32::MAX as u32 {
        return Err(AetherError::InvalidInput("BMP dimensions exceed i32".into()));
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let bpp = if img.has_alpha { 32u16 } else { 24u16 };
    let raw_row = w
        .checked_mul((bpp / 8) as usize)
        .ok_or_else(|| AetherError::InvalidInput("BMP row overflow".into()))?;
    let stride = (raw_row + 3) & !3;
    let img_bytes = stride
        .checked_mul(h)
        .ok_or_else(|| AetherError::InvalidInput("BMP size overflow".into()))?;
    let file_size = 54usize
        .checked_add(img_bytes)
        .ok_or_else(|| AetherError::InvalidInput("BMP file size overflow".into()))?;
    let file_size_u32 = u32::try_from(file_size)
        .map_err(|_| AetherError::InvalidInput("BMP exceeds 4 GiB".into()))?;
    let img_bytes_u32 = u32::try_from(img_bytes)
        .map_err(|_| AetherError::InvalidInput("BMP image exceeds 4 GiB".into()))?;

    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size_u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(img.width as i32).to_le_bytes());
    out.extend_from_slice(&(img.height as i32).to_le_bytes()); // positive = bottom-up
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&bpp.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&img_bytes_u32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // ~72 DPI X
    out.extend_from_slice(&2835i32.to_le_bytes()); // ~72 DPI Y
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let pad = stride - raw_row;
    for by in 0..h {
        let sy = h - 1 - by;
        let row = &img.rgba[sy * w * 4..(sy + 1) * w * 4];
        for px in row.chunks_exact(4) {
            out.push(px[2]);
            out.push(px[1]);
            out.push(px[0]);
            if img.has_alpha {
                out.push(px[3]);
            }
        }
        for _ in 0..pad {
            out.push(0);
        }
    }
    Ok(out)
}

fn extract_mask_channel(val: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let maxv = mask >> shift;
    let raw = (val & mask) >> shift;
    if maxv == 255 {
        raw as u8
    } else {
        ((u64::from(raw) * 255 + u64::from(maxv) / 2) / u64::from(maxv)) as u8
    }
}

/// Decode uncompressed 24/32-bit `BITMAPINFOHEADER` (or V4/V5) BMP bytes into top-to-bottom RGBA8.
pub fn decode_bmp(bytes: &[u8]) -> Result<Image8, AetherError> {
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return Err(AetherError::ParseError("invalid or truncated BMP header".into()));
    }
    let pixel_off = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let dib_size = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
    if dib_size < 40 {
        return Err(AetherError::ParseError(format!("unsupported BMP DIB size {dib_size}")));
    }
    let dib_end = 14usize
        .checked_add(dib_size)
        .ok_or_else(|| AetherError::ParseError("BMP DIB offset overflow".into()))?;
    if dib_end > bytes.len() || pixel_off < dib_end || pixel_off > bytes.len() {
        return Err(AetherError::ParseError("invalid BMP pixel/DIB offset".into()));
    }
    let raw_w = i32::from_le_bytes(bytes[18..22].try_into().unwrap());
    let raw_h = i32::from_le_bytes(bytes[22..26].try_into().unwrap());
    if raw_w <= 0 || raw_h == 0 {
        return Err(AetherError::ParseError("invalid BMP dimensions".into()));
    }
    let width = raw_w as u32;
    let height = raw_h.unsigned_abs();
    let top_down = raw_h < 0;
    let planes = u16::from_le_bytes(bytes[26..28].try_into().unwrap());
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    let compression = u32::from_le_bytes(bytes[30..34].try_into().unwrap());
    if planes != 1 || (bpp != 24 && bpp != 32) {
        return Err(AetherError::ParseError(format!("unsupported BMP planes={planes} bpp={bpp}")));
    }
    let n = checked_pixel_count(width, height)?;
    let w = width as usize;
    let h = height as usize;
    let raw_row = w
        .checked_mul((bpp / 8) as usize)
        .ok_or_else(|| AetherError::ParseError("BMP row overflow".into()))?;
    let stride = (raw_row + 3) & !3;
    let need = stride
        .checked_mul(h)
        .ok_or_else(|| AetherError::ParseError("BMP payload overflow".into()))?;
    let end = pixel_off
        .checked_add(need)
        .ok_or_else(|| AetherError::ParseError("BMP offset overflow".into()))?;
    if end > bytes.len() {
        return Err(AetherError::ParseError("truncated BMP pixel data".into()));
    }

    let masks = match (compression, bpp) {
        (0, _) => None,
        (3, 32) => {
            let mbase = if dib_size >= 56 { 54 } else {
                // BI_BITFIELDS masks may immediately follow 40-byte BITMAPINFOHEADER.
                if 54 + 12 > bytes.len() || pixel_off < 54 + 12 {
                    return Err(AetherError::ParseError("truncated BMP BI_BITFIELDS masks".into()));
                }
                54
            };
            let rm = u32::from_le_bytes(bytes[mbase..mbase + 4].try_into().unwrap());
            let gm = u32::from_le_bytes(bytes[mbase + 4..mbase + 8].try_into().unwrap());
            let bm = u32::from_le_bytes(bytes[mbase + 8..mbase + 12].try_into().unwrap());
            let am = if dib_size >= 56 && mbase + 16 <= dib_end {
                u32::from_le_bytes(bytes[mbase + 12..mbase + 16].try_into().unwrap())
            } else {
                0
            };
            if rm == 0 || gm == 0 || bm == 0 || (rm & gm) != 0 || (rm & bm) != 0 || (gm & bm) != 0 {
                return Err(AetherError::ParseError("invalid BMP BI_BITFIELDS masks".into()));
            }
            if am != 0 && ((am & rm) != 0 || (am & gm) != 0 || (am & bm) != 0) {
                return Err(AetherError::ParseError("overlapping BMP alpha mask".into()));
            }
            Some((rm, gm, bm, am))
        }
        _ => {
            return Err(AetherError::ParseError(format!(
                "unsupported BMP compression={compression} bpp={bpp}"
            )));
        }
    };

    let has_alpha = bpp == 32 && masks.map_or(true, |m| m.3 != 0);
    let mut rgba = alloc_rgba(n)?;
    for dy in 0..h {
        let sy = if top_down { dy } else { h - 1 - dy };
        let row = &bytes[pixel_off + sy * stride..pixel_off + sy * stride + raw_row];
        let dst_row = &mut rgba[dy * w * 4..(dy + 1) * w * 4];
        if bpp == 24 {
            for (src, dst) in row.chunks_exact(3).zip(dst_row.chunks_exact_mut(4)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            }
        } else if let Some((rm, gm, bm, am)) = masks {
            for (src, dst) in row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                let v = u32::from_le_bytes(src.try_into().unwrap());
                dst[0] = extract_mask_channel(v, rm);
                dst[1] = extract_mask_channel(v, gm);
                dst[2] = extract_mask_channel(v, bm);
                dst[3] = if am != 0 { extract_mask_channel(v, am) } else { 255 };
            }
        } else {
            for (src, dst) in row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }
        }
    }
    Ok(Image8 { width, height, has_alpha, rgba })
}

// ---------------------------------------------------------------------------
// Radiance HDR (.hdr) — RGBE uncompressed & Ward adaptive scanline RLE
// ---------------------------------------------------------------------------

/// Convert IEEE-754 float32 linear RGB into Greg Ward RGBE bytes (matching Blender `radhdr.cc`).
pub fn rgbe_encode_pixel(rgb: [f32; 3]) -> Result<[u8; 4], AetherError> {
    if rgb.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(AetherError::InvalidInput("RGBE pixel must be finite and non-negative".into()));
    }
    let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
    if max_c < 1e-32 {
        return Ok([0, 0, 0, 0]);
    }
    // Extract IEEE-754 binary exponent so max_c = m * 2^exp with m in [0.5, 1.0).
    let bits = max_c.to_bits();
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    let (m, exp) = if raw_exp == 0 {
        // Subnormal: normalize in f64 (already >= 1e-32).
        let e = (max_c as f64).log2().floor() as i32 + 1;
        ((max_c as f64) * 2f64.powi(-e), e)
    } else {
        let e = raw_exp - 126; // so 1.0 -> 2^1 * 0.5 -> m=0.5, exp=1
        let m_bits = (bits & 0x007F_FFFF) | (126u32 << 23);
        (f32::from_bits(m_bits) as f64, e)
    };
    let e_byte = exp + 128;
    if !(1..=255).contains(&e_byte) {
        return Err(AetherError::InvalidInput("RGBE exponent out of range".into()));
    }
    let scale = m * 256.0 / (max_c as f64);
    let q = |v: f32| -> u8 { ((v as f64) * scale).floor().clamp(0.0, 255.0) as u8 };
    Ok([q(rgb[0]), q(rgb[1]), q(rgb[2]), e_byte as u8])
}

/// Convert Greg Ward RGBE bytes into linear float32 RGB (matching Blender `IMB_loadhdr`: `c * 2^(e - 136)`).
pub fn rgbe_decode_pixel(rgbe: [u8; 4]) -> [f32; 3] {
    if rgbe[3] == 0 {
        return [0.0, 0.0, 0.0];
    }
    let f = (2f64.powi(rgbe[3] as i32 - 136)) as f32;
    [rgbe[0] as f32 * f, rgbe[1] as f32 * f, rgbe[2] as f32 * f]
}

fn hdr_write_rle_channel(out: &mut Vec<u8>, ch: &[u8]) {
    let mut x = 0usize;
    let w = ch.len();
    while x < w {
        let mut run = 1usize;
        while x + run < w && run < 127 && ch[x + run] == ch[x] {
            run += 1;
        }
        if run >= 4 {
            out.push((128 + run) as u8);
            out.push(ch[x]);
            x += run;
        } else {
            let start = x;
            let mut lit = 0usize;
            while x < w && lit < 128 {
                let mut peek = 1usize;
                while x + peek < w && peek < 4 && ch[x + peek] == ch[x] {
                    peek += 1;
                }
                if peek >= 4 && lit > 0 {
                    break;
                }
                x += 1;
                lit += 1;
            }
            out.push(lit as u8);
            out.extend_from_slice(&ch[start..start + lit]);
        }
    }
}

/// Encode linear float32 RGB image to Radiance `.hdr` (`-Y h +X w`).
/// Uses Ward adaptive scanline RLE when `rle == true` and `8 <= width <= 32767`.
pub fn encode_hdr(img: &ImageF32, rle: bool) -> Result<Vec<u8>, AetherError> {
    let n = checked_pixel_count(img.width, img.height)?;
    if img.rgb.len() != n {
        return Err(AetherError::InvalidInput("HDR pixel buffer mismatch".into()));
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let header = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {h} +X {w}\n");
    let mut out = Vec::with_capacity(header.len() + n * 4);
    out.extend_from_slice(header.as_bytes());
    let use_rle = rle && (8..=0x7FFF).contains(&w);
    let mut ch_buf = if use_rle { [vec![0u8; w], vec![0u8; w], vec![0u8; w], vec![0u8; w]] } else { [vec![], vec![], vec![], vec![]] };
    for y in 0..h {
        let row = &img.rgb[y * w..(y + 1) * w];
        if use_rle {
            out.extend_from_slice(&[2, 2, (w >> 8) as u8, (w & 0xFF) as u8]);
            for (x, &px) in row.iter().enumerate() {
                let rgbe = rgbe_encode_pixel(px)?;
                for c in 0..4 {
                    ch_buf[c][x] = rgbe[c];
                }
            }
            for c in 0..4 {
                hdr_write_rle_channel(&mut out, &ch_buf[c]);
            }
        } else {
            for &px in row {
                out.extend_from_slice(&rgbe_encode_pixel(px)?);
            }
        }
    }
    Ok(out)
}

fn read_hdr_line<'a>(bytes: &'a [u8], pos: &mut usize) -> Result<&'a str, AetherError> {
    let start = *pos;
    let rel = bytes[start..]
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| AetherError::ParseError("unterminated HDR header line".into()))?;
    *pos = start + rel + 1;
    let line = bytes[start..start + rel].strip_suffix(b"\r").unwrap_or(&bytes[start..start + rel]);
    std::str::from_utf8(line).map_err(|_| AetherError::ParseError("non-UTF8 HDR header".into()))
}

/// Decode Radiance `.hdr` (uncompressed or Ward adaptive RLE `32-bit_rle_rgbe`) into top-to-bottom linear RGB float32.
/// Header metadata (`EXPOSURE=`, `GAMMA=`, comments) is ignored; pixel values are raw RGBE decoded via `c * 2^(e - 136)`.
pub fn decode_hdr(bytes: &[u8]) -> Result<ImageF32, AetherError> {
    decode_hdr_with_metadata(bytes).map(|(img,_)|img)
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct HdrMetadata { pub exposure:f64, pub gamma:Option<f64> }

/// Preserve raw RGBE values. Repeated exposures multiply, last GAMMA wins.
pub fn decode_hdr_with_metadata(bytes:&[u8])->Result<(ImageF32,HdrMetadata),AetherError>{
    let mut metadata=HdrMetadata{exposure:1.,gamma:None};
    if bytes.len() < 16 {
        return Err(AetherError::ParseError("truncated HDR header".into()));
    }
    let mut pos = 0usize;
    let magic = read_hdr_line(bytes, &mut pos)?;
    if magic != "#?RADIANCE" && magic != "#?RGBE" {
        return Err(AetherError::ParseError("invalid Radiance HDR magic".into()));
    }
    loop {
        let line = read_hdr_line(bytes, &mut pos)?;
        if line.is_empty() {
            break;
        }
        if let Some((key,value))=line.split_once('=') {
            if matches!(key,"EXPOSURE"|"GAMMA") {
                let err=||AetherError::ParseError(format!("Invalid HDR {key}"));
                let n=value.trim().parse::<f64>().map_err(|_|err())?;
                if !n.is_finite() || n<=0. {return Err(err());}
                if key=="GAMMA" {metadata.gamma=Some(n);}
                else {metadata.exposure*=n;if !metadata.exposure.is_finite() || metadata.exposure==0. {return Err(err());}}
            }
        }
        if let Some(fmt) = line.strip_prefix("FORMAT=") {
            if fmt.trim() != "32-bit_rle_rgbe" {
                return Err(AetherError::ParseError(format!("unsupported HDR format '{fmt}'")));
            }
        }
    }
    let res = read_hdr_line(bytes, &mut pos)?;
    let toks: Vec<&str> = res.split_whitespace().collect();
    if toks.len() != 4 || (toks[0] != "-Y" && toks[0] != "+Y") || (toks[2] != "+X" && toks[2] != "-X") {
        return Err(AetherError::ParseError(format!("unsupported HDR resolution '{res}'")));
    }
    let y_flip = toks[0] == "+Y";
    let x_flip = toks[2] == "-X";
    let height: u32 = toks[1].parse().map_err(|_| AetherError::ParseError("bad HDR height".into()))?;
    let width: u32 = toks[3].parse().map_err(|_| AetherError::ParseError("bad HDR width".into()))?;
    let n = checked_pixel_count(width, height)?;
    let w = width as usize;
    let h = height as usize;
    let mut rgb = Vec::new();
    rgb.try_reserve_exact(n)
        .map_err(|_| AetherError::ParseError("HDR buffer allocation failed".into()))?;
    rgb.resize(n, [0.0f32; 3]);
    let mut scan = vec![[0u8; 4]; w];

    for dy in 0..h {
        let raw_need = w
            .checked_mul(4)
            .ok_or_else(|| AetherError::ParseError("HDR scanline overflow".into()))?;
        if pos + 4 > bytes.len() {
            return Err(AetherError::ParseError("truncated HDR scanline".into()));
        }
        let b0 = bytes[pos];
        let b1 = bytes[pos + 1];
        let b2 = bytes[pos + 2];
        let b3 = bytes[pos + 3];
        let is_new_rle = w >= 8 && w <= 0x7FFF && b0 == 2 && b1 == 2 && (b2 & 0x80) == 0 && (((b2 as usize) << 8) | (b3 as usize)) == w;
        if is_new_rle {
            pos += 4;
            for c in 0..4 {
                let mut x = 0usize;
                while x < w {
                    if pos >= bytes.len() {
                        return Err(AetherError::ParseError("truncated HDR RLE count".into()));
                    }
                    let count = bytes[pos] as usize;
                    pos += 1;
                    if count == 0 {
                        return Err(AetherError::ParseError("invalid HDR RLE packet count".into()));
                    }
                    if count > 128 {
                        let run = count - 128;
                        if x + run > w || pos >= bytes.len() {
                            return Err(AetherError::ParseError("HDR RLE run out of bounds".into()));
                        }
                        let val = bytes[pos];
                        pos += 1;
                        for k in 0..run {
                            scan[x + k][c] = val;
                        }
                        x += run;
                    } else {
                        if x + count > w || pos + count > bytes.len() {
                            return Err(AetherError::ParseError("HDR RLE literal out of bounds".into()));
                        }
                        for k in 0..count {
                            scan[x + k][c] = bytes[pos + k];
                        }
                        pos += count;
                        x += count;
                    }
                }
            }
        } else {
            let end = pos
                .checked_add(raw_need)
                .ok_or_else(|| AetherError::ParseError("HDR offset overflow".into()))?;
            if end > bytes.len() {
                return Err(AetherError::ParseError("truncated uncompressed HDR scanline".into()));
            }
            for x in 0..w {
                let p = pos + x * 4;
                scan[x] = [bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]];
            }
            pos = end;
        }
        let target_y = if y_flip { h - 1 - dy } else { dy };
        for x in 0..w {
            let tx = if x_flip { w - 1 - x } else { x };
            rgb[target_y * w + tx] = rgbe_decode_pixel(scan[x]);
        }
    }
    Ok((ImageF32 { width, height, rgb },metadata))
}

// ---------------------------------------------------------------------------
// PNG (.png) — pure-Rust bidirectional codec reusing crate::zlib_*
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn png_push_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(ctype);
    out.extend_from_slice(payload);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let ai = a as i32;
    let bi = b as i32;
    let ci = c as i32;
    let p = ai + bi - ci;
    let pa = (p - ai).abs();
    let pb = (p - bi).abs();
    let pc = (p - ci).abs();
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

#[path = "codex_tiff.rs"]
mod codex_tiff;
pub use codex_tiff::{decode_tiff, encode_tiff};

#[path = "codex_png.rs"]
mod codex_png;
pub use codex_png::{decode_png,decode_png16,encode_png,encode_png16,Image16};

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern_img(w: u32, h: u32, has_alpha: bool) -> Image8 {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let r = if x < w / 3 { 12 } else { ((x * 29 + y * 7) % 256) as u8 };
                let g = if x < w / 3 { 200 } else { ((y * 37 + 19) % 256) as u8 };
                let b = ((x ^ y) * 17 % 256) as u8;
                let a = if has_alpha { ((x * 13 + y * 31) % 256) as u8 } else { 255 };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        Image8::new(w, h, has_alpha, rgba).unwrap()
    }

    #[test]
    fn tga_raw_and_rle_roundtrip_both_origins() {
        for has_alpha in [false, true] {
            for top_down in [false, true] {
                let img = pattern_img(19, 13, has_alpha);
                let raw = encode_tga_raw(&img, top_down).unwrap();
                let rle = encode_tga_rle(&img, top_down).unwrap();
                assert_eq!(decode_tga(&raw).unwrap(), img);
                assert_eq!(decode_tga(&rle).unwrap(), img);
                assert!(decode_tga(&raw[..raw.len() - 1]).is_err());
                assert!(decode_tga(&rle[..rle.len() - 1]).is_err());
            }
        }
    }

    #[test]
    fn tga_gray_and_rgb555_exact() {
        fn make_tga(kind:u8,depth:u8,desc:u8,pixels:&[u8])->Vec<u8>{
            let mut tga=vec![0u8;18];
            tga[2]=kind;
            tga[12..14].copy_from_slice(&3u16.to_le_bytes());
            tga[14..16].copy_from_slice(&2u16.to_le_bytes());
            tga[16]=depth;
            tga[17]=desc;
            tga.extend_from_slice(pixels);
            tga
        }
        let gray=make_tga(3,8,0x20,&[0,31,255,1,128,63]);
        let im=decode_tga(&gray).unwrap();
        assert_eq!((im.width,im.height,im.has_alpha),(3,2,false));
        assert_eq!(im.rgba,[0,31,255,1,128,63].iter().flat_map(|&v|[v,v,v,255]).collect::<Vec<_>>());
        let rle=make_tga(11,8,0x20,&[0x82,31,2,1,128,63]);
        assert_eq!(decode_tga(&rle).unwrap().rgba,[31,31,31,1,128,63].iter().flat_map(|&v|[v,v,v,255]).collect::<Vec<_>>());
        let gray16=make_tga(3,16,0x28,&[0,255,31,128,255,0,1,255,128,128,63,255]);
        let im=decode_tga(&gray16).unwrap();
        assert!(im.has_alpha);
        assert_eq!(im.rgba,vec![0,0,0,255,31,31,31,128,255,255,255,0,1,1,1,255,128,128,128,128,63,63,63,255]);
        let packed=[0x8000_u16,0xfc00,0x83e0,0x801f,0x7fff,0x0c63].iter().flat_map(|v|v.to_le_bytes()).collect::<Vec<_>>();
        let rgb16=make_tga(2,16,0x21,&packed);
        let im=decode_tga(&rgb16).unwrap();
        assert!(!im.has_alpha);
        assert_eq!(im.rgba,vec![0,0,0,255,255,0,0,255,0,255,0,255,0,0,255,255,255,255,255,255,24,24,24,255]);
        assert!(decode_tga(&rle[..rle.len()-1]).is_err());
        assert!(decode_tga(&rgb16[..rgb16.len()-1]).is_err());
    }

    #[test]
    fn bmp_roundtrip_padding_and_top_down_and_bitfields() {
        for has_alpha in [false, true] {
            // width=13 forces non-zero row padding for 24-bit BGR (39 -> 40 bytes)
            let img = pattern_img(13, 9, has_alpha);
            let bmp = encode_bmp(&img).unwrap();
            assert_eq!(decode_bmp(&bmp).unwrap(), img);
            assert!(decode_bmp(&bmp[..bmp.len() - 1]).is_err());
        }
        // Flip height negative for top-down decode coverage
        let img = pattern_img(5, 3, false);
        let mut td = encode_bmp(&img).unwrap();
        let neg_h = -3i32;
        td[22..26].copy_from_slice(&neg_h.to_le_bytes());
        let dec = decode_bmp(&td).unwrap();
        assert_eq!(dec.width, 5);
        assert_eq!(dec.height, 3);
        assert_eq!(&dec.rgba[0..4], &img.rgba[(2 * 5 * 4)..(2 * 5 * 4 + 4)]);
    }

    #[test]
    fn hdr_uncompressed_and_rle_roundtrip_and_guards() {
        let mut rgb = Vec::new();
        for y in 0..10u32 {
            for x in 0..16u32 {
                if x < 8 {
                    rgb.push([1.5, 0.25, 0.0]);
                } else {
                    rgb.push([(x as f32) * 0.5, (y as f32) * 0.75, 4.0]);
                }
            }
        }
        let img = ImageF32::new(16, 10, rgb).unwrap();
        let raw = encode_hdr(&img, false).unwrap();
        let rle = encode_hdr(&img, true).unwrap();
        assert!(rle.len() < raw.len());
        let d_raw = decode_hdr(&raw).unwrap();
        let d_rle = decode_hdr(&rle).unwrap();
        assert_eq!(d_raw, d_rle);
        for (a, b) in img.rgb.iter().zip(&d_rle.rgb) {
            for c in 0..3 {
                let tol = a[c].abs() * 0.02 + 1e-6;
                assert!((a[c] - b[c]).abs() <= tol, "a={} b={}", a[c], b[c]);
            }
        }
        assert!(decode_hdr(&rle[..rle.len() - 1]).is_err());
        assert!(rgbe_encode_pixel([-0.1, 0.0, 0.0]).is_err());
        assert!(rgbe_encode_pixel([f32::NAN, 0.0, 0.0]).is_err());
    }

    #[test]
    fn hdr_rle_accepts_128_literal_packets() {
        let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 128\n".to_vec();
        hdr.extend_from_slice(&[2, 2, 0, 128]);

        for channel in 0..4 {
            hdr.push(128);
            hdr.extend((0..128).map(|i| match channel {
                0 => i as u8,
                1 => 64,
                2 => 32,
                _ => 129,
            }));
        }

        let image = decode_hdr(&hdr).unwrap();
        assert_eq!(image.width, 128);
        assert_eq!(image.height, 1);
        for (r, pixel) in image.rgb.iter().enumerate() {
            assert_eq!(*pixel, [r as f32 / 128.0, 0.5, 0.25]);
        }

        let mut truncated = hdr;
        truncated.pop();
        assert!(decode_hdr(&truncated).is_err());
    }

    #[test]
    fn png_roundtrip_and_crc_and_truncation_guards() {
        for has_alpha in [false, true] {
            let img = pattern_img(23, 17, has_alpha);
            let png = encode_png(&img).unwrap();
            assert_eq!(decode_png(&png).unwrap(), img);
            let mut bad_crc = png.clone();
            let last = bad_crc.len() - 1;
            bad_crc[last] ^= 0x01;
            assert!(decode_png(&bad_crc).is_err());
            assert!(decode_png(&png[..png.len() - 4]).is_err());
        }
    }

    #[test]
    fn png_decodes_all_five_filters() {
        // 4x2 RGB with filter bytes 0, 1, 2, 3, 4 exercised across rows
        let rows: Vec<[u8; 4]> = vec![
            [10, 20, 30, 255], [40, 50, 60, 255], [70, 80, 90, 255], [100, 110, 120, 255],
            [15, 25, 35, 255], [45, 55, 65, 255], [85, 95, 105, 255], [115, 125, 135, 255],
        ];
        for filt in 0..=4u8 {
            let mut raw = Vec::new();
            let row0: Vec<u8> = rows[0..4].iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            let row1: Vec<u8> = rows[4..8].iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            raw.push(0);
            raw.extend_from_slice(&row0);
            raw.push(filt);
            for i in 0..row1.len() {
                let left = if i >= 3 { row1[i - 3] } else { 0 };
                let up = row0[i];
                let up_left = if i >= 3 { row0[i - 3] } else { 0 };
                let pred = match filt {
                    0 => 0,
                    1 => left,
                    2 => up,
                    3 => (((left as u16) + (up as u16)) / 2) as u8,
                    4 => paeth(left, up, up_left),
                    _ => unreachable!(),
                };
                raw.push(row1[i].wrapping_sub(pred));
            }
            let mut png = PNG_SIGNATURE.to_vec();
            let mut ihdr = [0u8; 13];
            ihdr[0..4].copy_from_slice(&4u32.to_be_bytes());
            ihdr[4..8].copy_from_slice(&2u32.to_be_bytes());
            ihdr[8] = 8;
            ihdr[9] = 2;
            png_push_chunk(&mut png, b"IHDR", &ihdr);
            png_push_chunk(&mut png, b"IDAT", &crate::zlib_compress_fixed_lz77(&raw));
            png_push_chunk(&mut png, b"IEND", &[]);
            let img = decode_png(&png).unwrap();
            assert_eq!(img.rgba.chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect::<Vec<_>>(), rows);
        }
    }

    #[test]
    fn dimension_overflow_guards_reject_forged_headers() {
        assert!(checked_pixel_count(0, 10).is_err());
        assert!(checked_pixel_count(MAX_IMAGE_DIM + 1, 1).is_err());
        assert!(checked_pixel_count(16_384, 16_384).is_err());
        let mut tga = [0u8; 18];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&u16::MAX.to_le_bytes());
        tga[14..16].copy_from_slice(&u16::MAX.to_le_bytes());
        tga[16] = 32;
        assert!(decode_tga(&tga).is_err());
    }
}

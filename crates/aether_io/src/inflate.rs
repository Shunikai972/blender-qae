//! Pure-Rust RFC 1950/1951 **zlib / DEFLATE** decompressor (`#![forbid(unsafe_code)]`).
//! Supports stored (`BTYPE=00`), fixed Huffman (`BTYPE=01`), and dynamic Huffman (`BTYPE=10`) blocks.
//! Zero external crates or C code — unlocks real Blender 5.2.2 LTS zlib-compressed `.fbx` & `.exr` import.

use aether_core::AetherError;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31,
    35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2,
    3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193,
    257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6,
    7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, buf: 0, bits: 0 }
    }
    fn fill(&mut self, need: u32) {
        while self.bits < need && self.pos < self.data.len() {
            self.buf |= (self.data[self.pos] as u64) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
    }
    fn read(&mut self, n: u32) -> Result<u32, AetherError> {
        if n == 0 { return Ok(0); }
        self.fill(n);
        if self.bits < n {
            return Err(AetherError::ParseError("DEFLATE unexpected EOF".into()));
        }
        let v = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(v)
    }
    fn align_byte(&mut self) {
        let rem = self.bits % 8;
        if rem > 0 {
            self.buf >>= rem;
            self.bits -= rem;
        }
    }
    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, AetherError> {
        self.align_byte();
        let mut out = Vec::with_capacity(n);
        while out.len() < n && self.bits >= 8 {
            out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
        let left = n - out.len();
        if self.pos + left > self.data.len() {
            return Err(AetherError::ParseError("DEFLATE stored block truncated".into()));
        }
        out.extend_from_slice(&self.data[self.pos..self.pos + left]);
        self.pos += left;
        Ok(out)
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, AetherError> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return Err(AetherError::ParseError("DEFLATE code length > 15".into()));
            }
            if l > 0 { counts[l as usize] += 1; }
        }
        let mut offs = [0u16; 16];
        for l in 1..15 {
            offs[l + 1] = offs[l] + counts[l];
        }
        let total = offs[15] + counts[15];
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offs[l as usize] as usize;
                if idx < symbols.len() {
                    symbols[idx] = sym as u16;
                    offs[l as usize] += 1;
                }
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, AetherError> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut idx = 0i32;
        for len in 1..=15 {
            code |= br.read(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(idx + (code - first)) as usize]);
            }
            idx += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(AetherError::ParseError("DEFLATE invalid Huffman symbol".into()))
    }
}

/// Decompress a raw RFC 1951 DEFLATE bitstream.
pub fn inflate_raw(src: &[u8], max_out: usize) -> Result<Vec<u8>, AetherError> {
    let mut br = BitReader::new(src);
    let mut out = Vec::with_capacity(max_out.min(1 << 20));
    loop {
        let bfinal = br.read(1)?;
        let btype = br.read(2)?;
        match btype {
            0 => {
                let hdr = br.read_bytes(4)?;
                let len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
                let nlen = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
                if (len ^ 0xFFFF) != nlen {
                    return Err(AetherError::ParseError("DEFLATE stored block len mismatch".into()));
                }
                if out.len() + len > max_out {
                    return Err(AetherError::ParseError("DEFLATE output exceeds limit".into()));
                }
                out.extend_from_slice(&br.read_bytes(len)?);
            }
            1 | 2 => {
                let (lit_tab, dist_tab) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    ll[0..144].fill(8);
                    ll[144..256].fill(9);
                    ll[256..280].fill(7);
                    ll[280..288].fill(8);
                    let dl = [5u8; 32];
                    (HuffTable::from_lengths(&ll)?, HuffTable::from_lengths(&dl)?)
                } else {
                    let hlit = br.read(5)? as usize + 257;
                    let hdist = br.read(5)? as usize + 1;
                    let hclen = br.read(4)? as usize + 4;
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = br.read(3)? as u8;
                    }
                    let cl_tab = HuffTable::from_lengths(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lens = Vec::with_capacity(total);
                    while lens.len() < total {
                        let sym = cl_tab.decode(&mut br)? as usize;
                        if sym < 16 {
                            lens.push(sym as u8);
                        } else if sym == 16 {
                            let rep = br.read(2)? as usize + 3;
                            let prev = *lens.last().ok_or_else(|| AetherError::ParseError("DEFLATE RLE without prev".into()))?;
                            for _ in 0..rep { lens.push(prev); }
                        } else if sym == 17 {
                            let rep = br.read(3)? as usize + 3;
                            lens.resize(lens.len() + rep, 0);
                        } else {
                            let rep = br.read(7)? as usize + 11;
                            lens.resize(lens.len() + rep, 0);
                        }
                    }
                    if lens.len() < total {
                        return Err(AetherError::ParseError("DEFLATE dynamic lens truncated".into()));
                    }
                    (HuffTable::from_lengths(&lens[..hlit])?, HuffTable::from_lengths(&lens[hlit..total])?)
                };
                loop {
                    let sym = lit_tab.decode(&mut br)? as usize;
                    if sym < 256 {
                        if out.len() >= max_out { return Err(AetherError::ParseError("DEFLATE output exceeds limit".into())); }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = sym - 257;
                        if li >= 29 { return Err(AetherError::ParseError("DEFLATE length code out of range".into())); }
                        let mlen = LEN_BASE[li] as usize + br.read(LEN_EXTRA[li] as u32)? as usize;
                        let di = dist_tab.decode(&mut br)? as usize;
                        if di >= 30 { return Err(AetherError::ParseError("DEFLATE dist code out of range".into())); }
                        let dist = DIST_BASE[di] as usize + br.read(DIST_EXTRA[di] as u32)? as usize;
                        if dist == 0 || dist > out.len() || out.len() + mlen > max_out {
                            return Err(AetherError::ParseError("DEFLATE invalid backreference".into()));
                        }
                        let start = out.len() - dist;
                        for k in 0..mlen {
                            let b = out[start + k];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err(AetherError::ParseError("DEFLATE reserved block type".into())),
        }
        if bfinal != 0 { break; }
    }
    Ok(out)
}

/// Decompress an RFC 1950 zlib-wrapped stream (`CMF`, `FLG`, DEFLATE payload, `Adler-32`).
pub fn zlib_decompress(src: &[u8], max_out: usize) -> Result<Vec<u8>, AetherError> {
    if src.len() < 6 {
        return Err(AetherError::ParseError("zlib stream too short".into()));
    }
    let cmf = src[0];
    let flg = src[1];
    if (cmf & 0x0F) != 8 || (((cmf as u16) << 8) | flg as u16) % 31 != 0 {
        return Err(AetherError::ParseError("Invalid zlib header".into()));
    }
    let start = if (flg & 0x20) != 0 { 6 } else { 2 };
    if start + 4 > src.len() {
        return Err(AetherError::ParseError("zlib header truncated".into()));
    }
    let out = inflate_raw(&src[start..src.len() - 4], max_out)?;
    let expected = u32::from_be_bytes(src[src.len() - 4..].try_into().unwrap());
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in &out {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let got = (s2 << 16) | s1;
    if got != expected {
        return Err(AetherError::ParseError(format!("zlib Adler-32 mismatch: got {got:#x}, expected {expected:#x}")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_zlib_fixed_lz77_compressor() {
        let payload = b"AETHER Blender 5.2.2 LTS pure-Rust zlib DEFLATE roundtrip! ".repeat(12);
        let compressed = crate::zlib_compress_fixed_lz77(&payload);
        assert!(compressed.len() < payload.len() / 4);
        let restored = zlib_decompress(&compressed, payload.len() + 64).unwrap();
        assert_eq!(restored, payload);
    }
}

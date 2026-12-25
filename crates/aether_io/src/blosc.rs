//! Blosc1 and bounded extended Blosc2 LZ4/Zlib/Zstandard blocks.
#[path = "codex_volumes/blosc2.rs"]
mod extended;
use crate::usdc::lz4_decompress_block;
use aether_core::AetherError;

const BLOSC_DOSHUFFLE: u8 = 0x01;
const BLOSC_MEMCPYED: u8 = 0x02;
const BLOSC_BITSHUFFLE: u8 = 0x04;
const BLOSC_DO_LZ4: u8 = 0x20;
const BLOSC_ZLIB: u8 = 0x60;
const BLOSC_ZSTD: u8 = 0x80;
const BLOSC_CODEC_MASK: u8 = 0xE0;

fn unshuffle_bytes(src: &[u8], typesize: usize) -> Vec<u8> {
    if typesize <= 1 || src.is_empty() {
        return src.to_vec();
    }
    let nelems = src.len() / typesize;
    let mut dst = vec![0u8; src.len()];
    for i in 0..nelems {
        for j in 0..typesize {
            dst[i * typesize + j] = src[j * nelems + i];
        }
    }
    let tail = nelems * typesize;
    if tail < src.len() {
        dst[tail..].copy_from_slice(&src[tail..]);
    }
    dst
}

fn unshuffle_bits(src: &[u8], size: usize) -> Vec<u8> {
    let n = src.len() / size;
    // Blosc1 v2 skips the entire transform on a partial group.
    if n % 8 != 0 {
        return src.to_vec();
    }
    let mut dst = src.to_vec();
    for byte in 0..size {
        for group in 0..n / 8 {
            let mut rows = [0u8; 8];
            for bit in 0..8 {
                let plane = src[(byte * 8 + bit) * (n / 8) + group];
                for (i, row) in rows.iter_mut().enumerate() {
                    *row |= ((plane >> i) & 1) << bit;
                }
            }
            for (i, row) in rows.iter().enumerate() {
                dst[(group * 8 + i) * size + byte] = *row;
            }
        }
    }
    dst
}

/// Decode Blosc1 chunks, respecting block offsets even when workers finish out of order.
pub fn blosc_decompress(src: &[u8], max_out: usize) -> Result<Vec<u8>, AetherError> {
    if src.len() < 16 {
        return Err(AetherError::ParseError("Blosc header too short".into()));
    }
    if matches!(src[0],3|4|5)&&src[2]&5==5{return extended::decompress_extended(src,max_out)}
    let flags = src[2];
    let typesize = src[3] as usize;
    let nbytes = u32::from_le_bytes(src[4..8].try_into().unwrap()) as usize;
    let blocksize = u32::from_le_bytes(src[8..12].try_into().unwrap()) as usize;
    let cbytes = u32::from_le_bytes(src[12..16].try_into().unwrap()) as usize;

    if !matches!(src[0],2|3) || nbytes > max_out.min(256<<20) || cbytes != src.len() || cbytes < 16
        || typesize == 0 || blocksize == 0 || flags & 5 == 5 {
        return Err(AetherError::ParseError(
            "Blosc header dimensions out of bounds".into(),
        ));
    }
    if (flags & BLOSC_MEMCPYED) != 0 {
        if nbytes.checked_add(16)!=Some(cbytes) {
            return Err(AetherError::ParseError(
                "Blosc memcpy payload truncated".into(),
            ));
        }
        return Ok(src[16..16 + nbytes].to_vec());
    }

    use std::io::Read;
    let bad = || AetherError::ParseError("Invalid Blosc1 block layout".into());
    let codec = flags & BLOSC_CODEC_MASK;
    if !matches!(src[0],2|3) || !matches!(codec, BLOSC_DO_LZ4 | BLOSC_ZLIB | BLOSC_ZSTD) || flags & 5 == 5 {
        return Err(bad());
    }
    let count = nbytes.div_ceil(blocksize);
    if count>1_048_576 {return Err(bad())}
    let end=count.checked_mul(4).and_then(|n|n.checked_add(16)).ok_or_else(bad)?;
    let starts: Vec<usize> = src
        .get(16..end)
        .filter(|_| end <= cbytes)
        .ok_or_else(bad)?
        .chunks_exact(4)
        .map(|v| u32::from_le_bytes(v.try_into().unwrap()) as usize)
        .collect();
    let mut order = starts.clone();
    order.sort_unstable();
    order.push(cbytes);
    if order[0] != end || order.windows(2).any(|p| p[0] >= p[1]) {
        return Err(bad());
    }
    let mut out = Vec::with_capacity(nbytes.min(1 << 20));
    for (i, start) in starts.into_iter().enumerate() {
        let expected = (nbytes - i * blocksize).min(blocksize);
        let mut data = &src[start..order[order.binary_search(&start).map_err(|_| bad())? + 1]];
        let split = flags & 0x10 == 0
            && expected == blocksize
            && typesize <= 16
            && expected / typesize >= 128;
        let streams = if split { typesize } else { 1 };
        if expected % streams != 0 {
            return Err(bad());
        }
        let size = expected / streams;
        let mut raw = Vec::new();
        for _ in 0..streams {
            let len =
                u32::from_le_bytes(data.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
            let end=4usize.checked_add(len).ok_or_else(bad)?;
            let block = data.get(4..end).ok_or_else(bad)?;
            data = &data[end..];
            let before = raw.len();
            if len == size {
                raw.extend_from_slice(block)
            } else if codec == BLOSC_DO_LZ4 {
                raw.extend_from_slice(&lz4_decompress_block(block, size)?)
            } else if codec == BLOSC_ZLIB {
                raw.extend_from_slice(&crate::zlib_decompress(block, size)?)
            } else {
                let mut input = block;
                let decoder =
                    ruzstd::decoding::StreamingDecoder::new(&mut input).map_err(|_| bad())?;
                decoder
                    .take(size as u64 + 1)
                    .read_to_end(&mut raw)
                    .map_err(|_| bad())?;
                if !input.is_empty() {
                    return Err(bad());
                }
            }
            if raw.len() - before != size {
                return Err(bad());
            }
        }
        if !data.is_empty() {
            return Err(bad());
        }
        match flags & 5 {
            BLOSC_BITSHUFFLE => out.extend(unshuffle_bits(&raw, typesize)),
            BLOSC_DOSHUFFLE => out.extend(unshuffle_bytes(&raw, typesize)),
            _ => out.extend(raw),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blosc_reference_blocks() {
        for (i, buf) in [
            include_bytes!("../../../tests/fixtures126/lz4.bin").as_slice(),
            include_bytes!("../../../tests/fixtures126/zstd.bin").as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let expected: Vec<u8> = (0..65536).map(|x| ((x / 4) % 131) as u8).collect();
            assert_eq!(buf[2] & 0xe4, [0x24, 0x84][i]);
            assert!(blosc_decompress(buf, expected.len()).unwrap() == expected);
            assert!(blosc_decompress(buf, expected.len() - 1).is_err());
            assert!(blosc_decompress(&buf[..buf.len() - 1], expected.len()).is_err());
        }
    }
}

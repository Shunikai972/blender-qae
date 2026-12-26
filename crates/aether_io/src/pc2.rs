//! Pure-Rust 3ds Max/Blender `.pc2` (Point Cache 2) binary reader & writer
//! ported from `upstream/blender/source/blender/modifiers/intern/MOD_meshcache_pc2.cc`.
//! Little-endian layout: `b"POINTCACHE2\0"`, `version: i32 = 1`, `verts_tot: i32`,
//! `start: f32`, `sampling: f32`, `frame_tot: i32`, then `frame_tot * verts_tot * 3 * f32`.

use aether_core::AetherError;

const PC2_MAGIC: &[u8; 12] = b"POINTCACHE2\0";

pub fn write_pc2_bytes(start: f32, sampling: f32, frames: &[Vec<[f64; 3]>]) -> Result<Vec<u8>, AetherError> {
    if frames.is_empty() {
        return Err(AetherError::InvalidInput("PC2 requires at least one frame".into()));
    }
    if !start.is_finite() || !sampling.is_finite() || sampling == 0.0 {
        return Err(AetherError::InvalidInput("PC2 requires finite start and non-zero finite sampling".into()));
    }
    let nf = i32::try_from(frames.len())
        .map_err(|_| AetherError::InvalidInput("PC2 frame count exceeds i32::MAX".into()))?;
    let nv = i32::try_from(frames[0].len())
        .map_err(|_| AetherError::InvalidInput("PC2 vertex count exceeds i32::MAX".into()))?;
    if frames.iter().any(|f| f.len() != nv as usize) {
        return Err(AetherError::InvalidInput("PC2 frames must share vertex count".into()));
    }
    let body_bytes = (nf as usize)
        .checked_mul(nv as usize)
        .and_then(|c| c.checked_mul(12))
        .and_then(|c| c.checked_add(32))
        .ok_or_else(|| AetherError::InvalidInput("PC2 payload size overflow".into()))?;
    let mut out = Vec::with_capacity(body_bytes);
    out.extend_from_slice(PC2_MAGIC);
    out.extend_from_slice(&1i32.to_le_bytes());
    out.extend_from_slice(&nv.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&sampling.to_le_bytes());
    out.extend_from_slice(&nf.to_le_bytes());
    for fr in frames {
        for v in fr {
            let fx = v[0] as f32;
            let fy = v[1] as f32;
            let fz = v[2] as f32;
            if !fx.is_finite() || !fy.is_finite() || !fz.is_finite() {
                return Err(AetherError::InvalidInput("PC2 contains non-finite vertex".into()));
            }
            out.extend_from_slice(&fx.to_le_bytes());
            out.extend_from_slice(&fy.to_le_bytes());
            out.extend_from_slice(&fz.to_le_bytes());
        }
    }
    Ok(out)
}

pub fn read_pc2_bytes(bytes: &[u8]) -> Result<(f32, f32, Vec<Vec<[f64; 3]>>), AetherError> {
    if bytes.len() < 32 || &bytes[0..12] != PC2_MAGIC {
        return Err(AetherError::ParseError("Invalid PC2 header magic".into()));
    }
    let nv = i32::from_le_bytes(bytes[16..20].try_into().unwrap());
    let start = f32::from_le_bytes(bytes[20..24].try_into().unwrap());
    let sampling = f32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let nf = i32::from_le_bytes(bytes[28..32].try_into().unwrap());
    if nf <= 0 || nv < 0 {
        return Err(AetherError::ParseError("Invalid PC2 dimensions".into()));
    }
    if !start.is_finite() || !sampling.is_finite() || sampling == 0.0 {
        return Err(AetherError::ParseError("Invalid PC2 timing header".into()));
    }
    let expected = (nf as usize)
        .checked_mul(nv as usize)
        .and_then(|c| c.checked_mul(12))
        .and_then(|c| c.checked_add(32))
        .ok_or_else(|| AetherError::ParseError("PC2 dimensions overflow".into()))?;
    if bytes.len() < expected {
        return Err(AetherError::ParseError("Truncated PC2 payload".into()));
    }
    let mut off = 32usize;
    let mut frames = Vec::with_capacity(nf as usize);
    for _ in 0..nf as usize {
        let mut pts = Vec::with_capacity(nv as usize);
        for _ in 0..nv as usize {
            let x = f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
            let y = f32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
            let z = f32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err(AetherError::ParseError("Non-finite PC2 vertex".into()));
            }
            pts.push([x as f64, y as f64, z as f64]);
            off += 12;
        }
        frames.push(pts);
    }
    Ok((start, sampling, frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc2_roundtrip_preserves_header_and_vertices() {
        let frames = vec![
            vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]],
            vec![[0.5, 0.0, 0.0], [1.5, 2.0, 3.0]],
        ];
        let bytes = write_pc2_bytes(1.0, 1.0, &frames).unwrap();
        let (st, smp, rf) = read_pc2_bytes(&bytes).unwrap();
        assert_eq!((st, smp), (1.0, 1.0));
        assert_eq!(rf, frames);
    }
}

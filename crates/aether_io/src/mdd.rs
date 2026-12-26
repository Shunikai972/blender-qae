//! Pure-Rust LightWave/Blender `.mdd` point cache binary reader & writer
//! ported from `upstream/blender/source/blender/modifiers/intern/MOD_meshcache_mdd.cc`.
//! Big-endian layout: `(frame_tot: i32, verts_tot: i32)`, `frame_tot * f32` timestamps,
//! followed by `frame_tot * verts_tot * 3 * f32` vertex positions.

use aether_core::AetherError;

/// Write frames (`frames[f][v] = [x, y, z]`) and timestamps (seconds) to `.mdd` binary format.
pub fn write_mdd_bytes(times: &[f32], frames: &[Vec<[f64; 3]>]) -> Result<Vec<u8>, AetherError> {
    if frames.is_empty() || times.len() != frames.len() {
        return Err(AetherError::InvalidInput("MDD requires matching non-empty times and frames".into()));
    }
    let nf_i32 = i32::try_from(frames.len())
        .map_err(|_| AetherError::InvalidInput("MDD frame count exceeds i32::MAX".into()))?;
    let nv_i32 = i32::try_from(frames[0].len())
        .map_err(|_| AetherError::InvalidInput("MDD vertex count exceeds i32::MAX".into()))?;
    let n_frames = nf_i32 as usize;
    let n_verts = nv_i32 as usize;
    if frames.iter().any(|f| f.len() != n_verts) {
        return Err(AetherError::InvalidInput("MDD frames must have identical vertex counts".into()));
    }
    if times.iter().any(|t| !t.is_finite()) {
        return Err(AetherError::InvalidInput("MDD timestamps must be finite".into()));
    }
    let cap = n_frames
        .checked_mul(n_verts)
        .and_then(|c| c.checked_mul(12))
        .and_then(|c| c.checked_add(n_frames.checked_mul(4)?))
        .and_then(|c| c.checked_add(8))
        .ok_or_else(|| AetherError::InvalidInput("MDD payload size overflow".into()))?;
    let mut out = Vec::with_capacity(cap);
    out.extend_from_slice(&nf_i32.to_be_bytes());
    out.extend_from_slice(&nv_i32.to_be_bytes());
    for &t in times {
        out.extend_from_slice(&t.to_be_bytes());
    }
    for fr in frames {
        for v in fr {
            let fx = v[0] as f32;
            let fy = v[1] as f32;
            let fz = v[2] as f32;
            if !fx.is_finite() || !fy.is_finite() || !fz.is_finite() {
                return Err(AetherError::InvalidInput("MDD contains non-finite vertex".into()));
            }
            out.extend_from_slice(&fx.to_be_bytes());
            out.extend_from_slice(&fy.to_be_bytes());
            out.extend_from_slice(&fz.to_be_bytes());
        }
    }
    Ok(out)
}

/// Read timestamps and per-frame vertex positions from `.mdd` binary bytes.
pub fn read_mdd_bytes(bytes: &[u8]) -> Result<(Vec<f32>, Vec<Vec<[f64; 3]>>), AetherError> {
    if bytes.len() < 8 {
        return Err(AetherError::ParseError("Truncated MDD header".into()));
    }
    let n_frames = i32::from_be_bytes(bytes[0..4].try_into().unwrap());
    let n_verts = i32::from_be_bytes(bytes[4..8].try_into().unwrap());
    if n_frames <= 0 || n_verts < 0 {
        return Err(AetherError::ParseError("Invalid MDD dimensions".into()));
    }
    let nf = n_frames as usize;
    let nv = n_verts as usize;
    let expected = nf
        .checked_mul(nv)
        .and_then(|c| c.checked_mul(12))
        .and_then(|c| c.checked_add(nf.checked_mul(4)?))
        .and_then(|c| c.checked_add(8))
        .ok_or_else(|| AetherError::ParseError("MDD dimensions overflow".into()))?;
    if bytes.len() < expected {
        return Err(AetherError::ParseError("Truncated MDD payload".into()));
    }
    let mut off = 8usize;
    let mut times = Vec::with_capacity(nf);
    for _ in 0..nf {
        let t = f32::from_be_bytes(bytes[off..off + 4].try_into().unwrap());
        if !t.is_finite() {
            return Err(AetherError::ParseError("Non-finite MDD timestamp".into()));
        }
        times.push(t);
        off += 4;
    }
    let mut frames = Vec::with_capacity(nf);
    for _ in 0..nf {
        let mut pts = Vec::with_capacity(nv);
        for _ in 0..nv {
            let x = f32::from_be_bytes(bytes[off..off + 4].try_into().unwrap());
            let y = f32::from_be_bytes(bytes[off + 4..off + 8].try_into().unwrap());
            let z = f32::from_be_bytes(bytes[off + 8..off + 12].try_into().unwrap());
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err(AetherError::ParseError("Non-finite MDD vertex".into()));
            }
            pts.push([x as f64, y as f64, z as f64]);
            off += 12;
        }
        frames.push(pts);
    }
    Ok((times, frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdd_roundtrip_preserves_timestamps_and_positions() {
        let times = [0.0_f32, 0.5, 1.0];
        let frames = vec![
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            vec![[0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
            vec![[0.0, 2.0, 0.5], [1.0, 2.0, 0.5]],
        ];
        let bytes = write_mdd_bytes(&times, &frames).unwrap();
        let (rt, rf) = read_mdd_bytes(&bytes).unwrap();
        assert_eq!(rt, times);
        assert_eq!(rf, frames);
    }
}

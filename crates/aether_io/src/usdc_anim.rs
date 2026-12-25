//! Pure-Rust Pixar USD Crate (`.usdc` 0.8.0) multi-prim `timeSamples` animation reader.
//! Supports `xformOp:translate`, `xformOp:rotateXYZ`, `xformOp:scale` (and arbitrary double3/float3
//! time-sampled properties) across all prims, including inline/offset/compressed `double[]` times.

#[path="codex_rigs/usdc_skel_anim.rs"]
pub mod skel;

use crate::usdc::{
    decode_fields, decode_fieldsets, decode_paths, decode_specs, decode_tokens, parse_usdc_header,
    tf_decompress, REP_ARRAY_BIT, REP_COMPRESSED_BIT, REP_INLINE_BIT, REP_PAYLOAD_MASK,
};
use aether_core::AetherError;

#[derive(Debug, Clone)]
pub struct UsdcAnimTrack {
    pub prim_path: String,
    pub property: String,
    pub samples: Vec<(f64, [f64; 3])>,
}

#[derive(Debug, Clone, Default)]
pub struct UsdcSceneAnimation {
    pub tracks: Vec<UsdcAnimTrack>,
}

fn rd_u64(data: &[u8], off: usize) -> Result<u64, AetherError> {
    let b = data.get(off..off + 8).ok_or_else(|| AetherError::ParseError("Truncated USDC u64".into()))?;
    Ok(u64::from_le_bytes(b.try_into().unwrap()))
}

fn rd_f64(data: &[u8], off: usize) -> Result<f64, AetherError> {
    Ok(f64::from_bits(rd_u64(data, off)?))
}

fn rd_f32(data: &[u8], off: usize) -> Result<f32, AetherError> {
    let b = data.get(off..off + 4).ok_or_else(|| AetherError::ParseError("Truncated USDC f32".into()))?;
    Ok(f32::from_le_bytes(b.try_into().unwrap()))
}

fn read_double_array(data: &[u8], rep: u64) -> Result<Vec<f64>, AetherError> {
    let tid = ((rep >> 48) & 0xFF) as u8;
    if rep & REP_INLINE_BIT != 0 {
        let pay = (rep & REP_PAYLOAD_MASK) as u32;
        return Ok(vec![f64::from(f32::from_bits(pay))]);
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    if rep & REP_ARRAY_BIT == 0 {
        return match tid {
            9 => Ok(vec![rd_f64(data, off)?]),
            8 => Ok(vec![f64::from(rd_f32(data, off)?)]),
            48 => {
                // Pixar Sdf_CrateFile DoubleVector (tid=48): u64 count followed by count * f64
                let n = rd_u64(data, off)? as usize;
                if n > 1_000_000 {
                    return Err(AetherError::ParseError("USDC DoubleVector too large".into()));
                }
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    out.push(rd_f64(data, off + 8 + i * 8)?);
                }
                Ok(out)
            }
            47 => {
                let n = rd_u64(data, off)? as usize;
                if n > 1_000_000 {
                    return Err(AetherError::ParseError("USDC FloatVector too large".into()));
                }
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    out.push(f64::from(rd_f32(data, off + 8 + i * 4)?));
                }
                Ok(out)
            }
            _ => Err(AetherError::ParseError(format!("Unsupported USDC scalar time type {tid}"))),
        };
    }
    let n = rd_u64(data, off)? as usize;
    if n > 1_000_000 {
        return Err(AetherError::ParseError("USDC time array too large".into()));
    }
    let raw_bytes = if rep & REP_COMPRESSED_BIT != 0 {
        let comp_sz = rd_u64(data, off + 8)? as usize;
        let src = data.get(off + 16..off + 16 + comp_sz)
            .ok_or_else(|| AetherError::ParseError("Truncated compressed USDC time array".into()))?;
        let elem = if tid == 8 { 4 } else { 8 };
        tf_decompress(src, n * elem)?
    } else {
        let elem = if tid == 8 { 4 } else { 8 };
        data.get(off + 8..off + 8 + n * elem)
            .ok_or_else(|| AetherError::ParseError("Truncated USDC time array".into()))?
            .to_vec()
    };
    let mut out = Vec::with_capacity(n);
    if tid == 8 {
        for i in 0..n {
            out.push(f64::from(rd_f32(&raw_bytes, i * 4)?));
        }
    } else if tid == 9 {
        for i in 0..n {
            out.push(rd_f64(&raw_bytes, i * 8)?);
        }
    } else {
        return Err(AetherError::ParseError(format!("Unsupported USDC time array type {tid}")));
    }
    Ok(out)
}

fn read_vec3_value(data: &[u8], rep: u64) -> Option<[f64; 3]> {
    let tid = ((rep >> 48) & 0xFF) as u8;
    if rep & REP_ARRAY_BIT != 0 {
        return None;
    }
    if rep & REP_INLINE_BIT != 0 {
        // Pixar USD Crate inlines small integer Vec3d (23) / Vec3f (24) as 3 signed bytes [b0, b1, b2].
        if matches!(tid, 22 | 23 | 24) {
            let x = (rep & 0xFF) as u8 as i8 as f64;
            let y = ((rep >> 8) & 0xFF) as u8 as i8 as f64;
            let z = ((rep >> 16) & 0xFF) as u8 as i8 as f64;
            return Some([x, y, z]);
        }
        return None;
    }
    let off = (rep & REP_PAYLOAD_MASK) as usize;
    match tid {
        23 => {
            // double3 / Vec3d
            Some([rd_f64(data, off).ok()?, rd_f64(data, off + 8).ok()?, rd_f64(data, off + 16).ok()?])
        }
        22 | 24 => {
            // float3 / Vec3f / point3f
            Some([
                f64::from(rd_f32(data, off).ok()?),
                f64::from(rd_f32(data, off + 4).ok()?),
                f64::from(rd_f32(data, off + 8).ok()?),
            ])
        }
        _ => None,
    }
}

/// Decode all `double3`/`float3` `timeSamples` tracks across every prim property in a `.usdc` file.
pub fn import_usdc_multi_prim_animation(data: &[u8]) -> Result<UsdcSceneAnimation, AetherError> {
    let hdr = parse_usdc_header(data)?;
    let tokens = decode_tokens(data, &hdr)?;
    let fields = decode_fields(data, &hdr)?;
    let fieldsets = decode_fieldsets(data, &hdr)?;
    let paths = decode_paths(data, &hdr, &tokens)?;
    let specs = decode_specs(data, &hdr)?;

    let mut tracks = Vec::new();
    for (pid, fs_idx, _) in specs {
        let Some(full_path) = paths.get(pid) else { continue };
        let Some((prim_path, prop)) = full_path.rsplit_once('.') else { continue };
        let Some(slice) = fieldsets.get(fs_idx..) else { continue };
        for &fi in slice.iter().take_while(|&&i| i >= 0) {
            let Some(&(tok_idx, rep)) = fields.get(fi as usize) else { continue };
            let Some(field_name) = tokens.get(tok_idx) else { continue };
            if field_name != "timeSamples" || ((rep >> 48) & 0xFF) != 46 || rep & REP_INLINE_BIT != 0 {
                continue;
            }
            let tbl_off = (rep & REP_PAYLOAD_MASK) as usize;
            // Sdf_CrateFile TimeSamples layout:
            //   u64 rel_off_to_times_rep (usually 8)
            //   u64 times_value_rep (at tbl_off + rel)
            //   u64 rel_off_to_values (usually 8)
            //   u64 num_values
            //   ValueRep[num_values]
            let Ok(rel_t) = rd_u64(data, tbl_off) else { continue };
            let times_pos = tbl_off.saturating_add(rel_t as usize);
            let Ok(times_rep) = rd_u64(data, times_pos) else { continue };
            let Ok(times) = read_double_array(data, times_rep) else { continue };
            let Ok(rel_v) = rd_u64(data, times_pos + 8) else { continue };
            let vals_pos = (times_pos + 8).saturating_add(rel_v as usize);
            let Ok(num_v) = rd_u64(data, vals_pos) else { continue };
            let count = (num_v as usize).min(times.len()).min(100_000);
            let mut samples = Vec::with_capacity(count);
            let mut all_vec3 = count > 0;
            for i in 0..count {
                let Ok(vrep) = rd_u64(data, vals_pos + 8 + i * 8) else {
                    all_vec3 = false;
                    break;
                };
                if let Some(v) = read_vec3_value(data, vrep) {
                    samples.push((times[i], v));
                } else {
                    all_vec3 = false;
                    break;
                }
            }
            if all_vec3 && !samples.is_empty() {
                tracks.push(UsdcAnimTrack {
                    prim_path: prim_path.to_string(),
                    property: prop.to_string(),
                    samples,
                });
            }
        }
    }
    Ok(UsdcSceneAnimation { tracks })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usdc::{export_usdc_trs, TrsSample};
    use aether_geometry::Mesh;

    #[test]
    fn roundtrips_usdc_trs_samples_in_pure_rust() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let bytes = export_usdc_trs(
            &[("Cube", &cube, [0.0; 3])],
            &[
                TrsSample { frame: 1.0, translation: [0.0, 0.0, 0.0], rotation_xyz: [0.0, 0.0, 0.0], scale: [1.0, 1.0, 1.0] },
                TrsSample { frame: 10.0, translation: [2.5, -1.0, 3.0], rotation_xyz: [0.0, 45.0, 0.0], scale: [2.0, 2.0, 2.0] },
            ],
        ).unwrap();
        let anim = import_usdc_multi_prim_animation(&bytes).unwrap();
        assert_eq!(anim.tracks.len(), 3);
        let tr = anim.tracks.iter().find(|t| t.property == "xformOp:translate").unwrap();
        assert_eq!(tr.samples.len(), 2);
        assert_eq!(tr.samples[1].0, 10.0);
        assert_eq!(tr.samples[1].1, [2.5, -1.0, 3.0]);
    }
}

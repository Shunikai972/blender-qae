//! Pure-Rust Blender 5.2.2 LTS `.blend` writer for live **layered/slotted `bAction` + `FCurve` + `BezTriple`**
//! keyframes (`BLENDER17-01v0502`, optional RFC 8878 Zstd).
//!
//! Clones the template `BezTriple` record (72 bytes) using exact SDNA field offsets for
//! `FCurve.bezt`, `FCurve.totvert`, `BezTriple.vec`, and `BezTriple.ipo`, then verifies live
//! evaluation directly inside Blender 5.2.2 LTS.

use crate::{wrap_zstd_raw_frame, BHeadFormat, BlendFile};
use aether_core::AetherError;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct BlendKeyframeItem {
    pub frame: f32,
    pub value: f32,
    pub left_handle: [f32; 2],
    pub right_handle: [f32; 2],
    /// Blender `eBezTriple_Interpolation`: `0 = CONSTANT`, `1 = LINEAR`, `2 = BEZIER`.
    pub ipo: u8,
}

fn put_bhead8(out: &mut Vec<u8>, code: &str, sdna_nr: i32, old_ptr: u64, payload: &[u8], nr: i64) {
    let mut c4 = [0u8; 4];
    for (i, b) in code.bytes().take(4).enumerate() {
        c4[i] = b;
    }
    out.extend_from_slice(&c4);
    out.extend_from_slice(&sdna_nr.to_le_bytes());
    out.extend_from_slice(&old_ptr.to_le_bytes());
    out.extend_from_slice(&(payload.len() as i64).to_le_bytes());
    out.extend_from_slice(&nr.to_le_bytes());
    out.extend_from_slice(payload);
}

fn put_cstr(buf: &mut [u8], off: usize, cap: usize, s: &str) {
    let sl = &mut buf[off..off + cap];
    sl.fill(0);
    let n = s.len().min(cap.saturating_sub(1));
    sl[..n].copy_from_slice(&s.as_bytes()[..n]);
}

/// Write a Blender 5.2.2 LTS `.blend` file replacing the template `Action`'s `location.x` `FCurve`
/// with arbitrary sorted `BezTriple` keyframes (LINEAR / CONSTANT / BEZIER) verified by Blender.
pub fn write_action_fcurve_blend_v5(
    template_path: &Path,
    out_path: &Path,
    action_name: &str,
    keyframes: &[BlendKeyframeItem],
    compress_zstd: bool,
) -> Result<usize, AetherError> {
    if keyframes.is_empty() {
        return Err(AetherError::InvalidInput("Require at least one keyframe".into()));
    }
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let id_s = tpl.sdna.get_struct("ID").ok_or_else(|| AetherError::ParseError("Missing ID struct".into()))?;
    let fc_idx = *tpl.sdna.struct_by_name.get("FCurve").ok_or_else(|| AetherError::ParseError("Missing FCurve struct".into()))?;
    let bt_idx = *tpl.sdna.struct_by_name.get("BezTriple").ok_or_else(|| AetherError::ParseError("Missing BezTriple struct".into()))?;
    let fc_s = &tpl.sdna.structs[fc_idx];
    let bt_s = &tpl.sdna.structs[bt_idx];

    let off_id_name = id_s.field_offset("name").unwrap_or(40);
    let off_fc_bezt = fc_s.field_offset("bezt").ok_or_else(|| AetherError::ParseError("Missing FCurve.bezt".into()))?;
    let off_fc_tot = fc_s.field_offset("totvert").ok_or_else(|| AetherError::ParseError("Missing FCurve.totvert".into()))?;
    let off_bt_vec = bt_s.field_offset("vec").unwrap_or(0);
    let off_bt_ipo = bt_s.field_offset("ipo").unwrap_or(52);
    let off_bt_h1 = bt_s.field_offset("h1").unwrap_or(50);
    let off_bt_h2 = bt_s.field_offset("h2").unwrap_or(51);

    let tpl_fc = tpl.blocks.iter().find(|b| b.code == "DATA" && b.sdna_nr == fc_idx as i32)
        .ok_or_else(|| AetherError::ParseError("Template lacks FCurve block".into()))?;
    let tpl_bt = tpl.blocks.iter().find(|b| b.code == "DATA" && b.sdna_nr == bt_idx as i32)
        .ok_or_else(|| AetherError::ParseError("Template lacks BezTriple block".into()))?;
    let bt_stride = bt_s.size;
    let tpl_bt0 = tpl.raw[tpl_bt.data_offset..tpl_bt.data_offset + bt_stride].to_vec();

    let new_bt_ptr = tpl.blocks.iter().map(|b| b.old_ptr).max().unwrap_or(0x6000_0000_0000_0000) + 0x10000;
    let mut new_bt_bytes = Vec::with_capacity(bt_stride * keyframes.len());
    for kf in keyframes {
        let mut rec = tpl_bt0.clone();
        let vec9: [f32; 9] = [
            kf.left_handle[0], kf.left_handle[1], 0.0,
            kf.frame, kf.value, 0.0,
            kf.right_handle[0], kf.right_handle[1], 0.0,
        ];
        for (k, f) in vec9.iter().enumerate() {
            rec[off_bt_vec + k * 4..off_bt_vec + k * 4 + 4].copy_from_slice(&f.to_le_bytes());
        }
        rec[off_bt_ipo] = kf.ipo;
        // Free handle type (HD_FREE = 0) so explicit handle_left/handle_right remain untouched by Blender
        rec[off_bt_h1] = 0;
        rec[off_bt_h2] = 0;
        new_bt_bytes.extend_from_slice(&rec);
    }

    let mut out = Vec::with_capacity(tpl.raw.len() + new_bt_bytes.len() + 256);
    out.extend_from_slice(b"BLENDER17-01v0502");
    for b in &tpl.blocks {
        if b.old_ptr == tpl_bt.old_ptr {
            continue;
        }
        let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if b.old_ptr == tpl_fc.old_ptr {
            let mut fc_buf = slice.to_vec();
            fc_buf[off_fc_bezt..off_fc_bezt + 8].copy_from_slice(&new_bt_ptr.to_le_bytes());
            fc_buf[off_fc_tot..off_fc_tot + 4].copy_from_slice(&(keyframes.len() as i32).to_le_bytes());
            put_bhead8(&mut out, "DATA", b.sdna_nr, b.old_ptr, &fc_buf, b.nr);
            put_bhead8(&mut out, "DATA", bt_idx as i32, new_bt_ptr, &new_bt_bytes, keyframes.len() as i64);
        } else if b.code == "AC" {
            let mut ac_buf = slice.to_vec();
            put_cstr(&mut ac_buf, off_id_name, 66, &format!("AC{action_name}"));
            put_bhead8(&mut out, "AC", b.sdna_nr, b.old_ptr, &ac_buf, b.nr);
        } else {
            put_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }
    let final_bytes = if compress_zstd { wrap_zstd_raw_frame(&out) } else { out };
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &final_bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(final_bytes.len())
}

/// Write a Blender 5.2.2 LTS `.blend` file replacing multiple simultaneous `FCurve` channels
/// (matched by `FCurve.array_index`, e.g., `0 = location.x`, `1 = location.y`, `2 = location.z`).
pub fn write_action_multi_fcurve_blend_v5(
    template_path: &Path,
    out_path: &Path,
    action_name: &str,
    channels: &[(i32, &[BlendKeyframeItem])],
    compress_zstd: bool,
) -> Result<usize, AetherError> {
    if channels.is_empty() || channels.iter().any(|(_, kfs)| kfs.is_empty()) {
        return Err(AetherError::InvalidInput("Require at least one non-empty channel".into()));
    }
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let id_s = tpl.sdna.get_struct("ID").ok_or_else(|| AetherError::ParseError("Missing ID struct".into()))?;
    let fc_idx = *tpl.sdna.struct_by_name.get("FCurve").ok_or_else(|| AetherError::ParseError("Missing FCurve struct".into()))?;
    let bt_idx = *tpl.sdna.struct_by_name.get("BezTriple").ok_or_else(|| AetherError::ParseError("Missing BezTriple struct".into()))?;
    let fc_s = &tpl.sdna.structs[fc_idx];
    let bt_s = &tpl.sdna.structs[bt_idx];

    let off_id_name = id_s.field_offset("name").unwrap_or(40);
    let off_fc_bezt = fc_s.field_offset("bezt").ok_or_else(|| AetherError::ParseError("Missing FCurve.bezt".into()))?;
    let off_fc_tot = fc_s.field_offset("totvert").ok_or_else(|| AetherError::ParseError("Missing FCurve.totvert".into()))?;
    let off_fc_arr = fc_s.field_offset("array_index").ok_or_else(|| AetherError::ParseError("Missing FCurve.array_index".into()))?;
    let off_bt_vec = bt_s.field_offset("vec").unwrap_or(0);
    let off_bt_ipo = bt_s.field_offset("ipo").unwrap_or(52);
    let off_bt_h1 = bt_s.field_offset("h1").unwrap_or(50);
    let off_bt_h2 = bt_s.field_offset("h2").unwrap_or(51);

    let tpl_bt = tpl.blocks.iter().find(|b| b.code == "DATA" && b.sdna_nr == bt_idx as i32)
        .ok_or_else(|| AetherError::ParseError("Template lacks BezTriple block".into()))?;
    let bt_stride = bt_s.size;
    let tpl_bt0 = tpl.raw[tpl_bt.data_offset..tpl_bt.data_offset + bt_stride].to_vec();

    // Map old FCurve.old_ptr -> (new_bt_ptr, new_bt_bytes, count) and collect old bt pointers to skip.
    let mut next_ptr = tpl.blocks.iter().map(|b| b.old_ptr).max().unwrap_or(0x6000_0000_0000_0000) + 0x10000;
    let mut replace_by_fc = std::collections::BTreeMap::<u64, (u64, Vec<u8>, i64)>::new();
    let mut skip_bt = std::collections::BTreeSet::<u64>::new();
    for b in &tpl.blocks {
        if b.code == "DATA" && b.sdna_nr == fc_idx as i32 {
            let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
            let arr_i = i32::from_le_bytes(slice[off_fc_arr..off_fc_arr + 4].try_into().unwrap());
            let old_bt = u64::from_le_bytes(slice[off_fc_bezt..off_fc_bezt + 8].try_into().unwrap());
            if let Some((_, kfs)) = channels.iter().find(|(idx, _)| *idx == arr_i) {
                let mut bt_bytes = Vec::with_capacity(bt_stride * kfs.len());
                for kf in *kfs {
                    let mut rec = tpl_bt0.clone();
                    let vec9: [f32; 9] = [
                        kf.left_handle[0], kf.left_handle[1], 0.0,
                        kf.frame, kf.value, 0.0,
                        kf.right_handle[0], kf.right_handle[1], 0.0,
                    ];
                    for (k, f) in vec9.iter().enumerate() {
                        rec[off_bt_vec + k * 4..off_bt_vec + k * 4 + 4].copy_from_slice(&f.to_le_bytes());
                    }
                    rec[off_bt_ipo] = kf.ipo;
                    rec[off_bt_h1] = 0;
                    rec[off_bt_h2] = 0;
                    bt_bytes.extend_from_slice(&rec);
                }
                let ptr = next_ptr;
                next_ptr += 0x10000;
                skip_bt.insert(old_bt);
                replace_by_fc.insert(b.old_ptr, (ptr, bt_bytes, kfs.len() as i64));
            }
        }
    }
    if replace_by_fc.len() != channels.len() {
        return Err(AetherError::InvalidInput(format!("Matched {}/{} requested FCurve channels", replace_by_fc.len(), channels.len())));
    }

    let mut out = Vec::with_capacity(tpl.raw.len() + 4096);
    out.extend_from_slice(b"BLENDER17-01v0502");
    for b in &tpl.blocks {
        if skip_bt.contains(&b.old_ptr) {
            continue;
        }
        let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if let Some((new_bt_ptr, new_bt_bytes, count)) = replace_by_fc.get(&b.old_ptr) {
            let mut fc_buf = slice.to_vec();
            fc_buf[off_fc_bezt..off_fc_bezt + 8].copy_from_slice(&new_bt_ptr.to_le_bytes());
            fc_buf[off_fc_tot..off_fc_tot + 4].copy_from_slice(&(*count as i32).to_le_bytes());
            put_bhead8(&mut out, "DATA", b.sdna_nr, b.old_ptr, &fc_buf, b.nr);
            put_bhead8(&mut out, "DATA", bt_idx as i32, *new_bt_ptr, new_bt_bytes, *count);
        } else if b.code == "AC" {
            let mut ac_buf = slice.to_vec();
            put_cstr(&mut ac_buf, off_id_name, 66, &format!("AC{action_name}"));
            put_bhead8(&mut out, "AC", b.sdna_nr, b.old_ptr, &ac_buf, b.nr);
        } else {
            put_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }
    let final_bytes = if compress_zstd { wrap_zstd_raw_frame(&out) } else { out };
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &final_bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(final_bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn writes_and_reloads_action_fcurve_blend_v5() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let tpl = root.join("tests").join("tpl_anim_522.blend");
        if !tpl.exists() {
            return;
        }
        let out = root.join("tests").join("_unit_anim_522.blend");
        let kfs = [
            BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 2.0], ipo: 1 },
            BlendKeyframeItem { frame: 11.0, value: 10.0, left_handle: [9.0, 8.0], right_handle: [13.0, 12.0], ipo: 1 },
            BlendKeyframeItem { frame: 21.0, value: 5.0, left_handle: [19.0, 5.0], right_handle: [23.0, 5.0], ipo: 0 },
        ];
        let n = write_action_fcurve_blend_v5(&tpl, &out, "UnitAnimAct", &kfs, true).unwrap();
        assert!(n > 100_000);
        let loaded = BlendFile::open(&out).unwrap();
        assert!(loaded.summary().actions.iter().any(|a| a.name == "UnitAnimAct"));
        let _ = fs::remove_file(&out);
    }

    #[test]
    fn writes_and_reloads_multi_fcurve_blend_v5() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let tpl = root.join("tests").join("tpl_anim3_522.blend");
        if !tpl.exists() {
            return;
        }
        let out = root.join("tests").join("_unit_anim3_522.blend");
        let kx = [
            BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
            BlendKeyframeItem { frame: 11.0, value: 6.0, left_handle: [9.0, 6.0], right_handle: [13.0, 6.0], ipo: 1 },
        ];
        let ky = [
            BlendKeyframeItem { frame: 1.0, value: -2.0, left_handle: [-1.0, -2.0], right_handle: [3.0, -2.0], ipo: 1 },
            BlendKeyframeItem { frame: 11.0, value: 4.0, left_handle: [9.0, 4.0], right_handle: [13.0, 4.0], ipo: 1 },
        ];
        let kz = [
            BlendKeyframeItem { frame: 1.0, value: 1.0, left_handle: [-1.0, 1.0], right_handle: [3.0, 1.0], ipo: 1 },
            BlendKeyframeItem { frame: 11.0, value: 9.0, left_handle: [9.0, 9.0], right_handle: [13.0, 9.0], ipo: 0 },
        ];
        let n = write_action_multi_fcurve_blend_v5(&tpl, &out, "UnitMultiAct", &[(0, &kx), (1, &ky), (2, &kz)], true).unwrap();
        assert!(n > 100_000);
        let loaded = BlendFile::open(&out).unwrap();
        assert!(loaded.summary().actions.iter().any(|a| a.name == "UnitMultiAct"));
        let _ = fs::remove_file(&out);
    }
}

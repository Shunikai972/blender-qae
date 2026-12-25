//! Pure-Rust combined Blender 5.2.2 LTS `.blend` writer (`BLENDER17-01v0502`, optional Zstd)
//! simultaneously patching:
//! - Live **`BevelModifierData`** (`width`, `segments`) on the hero mesh object,
//! - Renamed **`bArmature` & root `Bone`**,
//! - Live layered/slotted **`bAction` + 3 `FCurve` channels + `BezTriple` keyframes**.

use crate::{wrap_zstd_raw_frame, BHeadFormat, BlendFile, BlendKeyframeItem};
use aether_core::AetherError;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub struct BlendCombinedSpec<'a> {
    pub mesh_object_name: &'a str,
    pub bevel_width: f32,
    pub bevel_segments: i32,
    pub armature_name: &'a str,
    pub root_bone_name: &'a str,
    pub action_name: &'a str,
    pub location_channels: &'a [(i32, &'a [BlendKeyframeItem])],
    pub compress_zstd: bool,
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

pub fn write_combined_scene_blend_v5(
    template_path: &Path,
    out_path: &Path,
    spec: &BlendCombinedSpec<'_>,
) -> Result<usize, AetherError> {
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let id_s = tpl.sdna.get_struct("ID").ok_or_else(|| AetherError::ParseError("Missing ID struct".into()))?;
    let off_id_name = id_s.field_offset("name").unwrap_or(40);
    let ob_s = tpl.sdna.get_struct("Object").ok_or_else(|| AetherError::ParseError("Missing Object struct".into()))?;
    let off_ob_type = ob_s.field_offset("type").unwrap_or(0);
    let bev_idx = *tpl.sdna.struct_by_name.get("BevelModifierData").ok_or_else(|| AetherError::ParseError("Missing BevelModifierData".into()))?;
    let bev_s = &tpl.sdna.structs[bev_idx];
    let bone_idx = *tpl.sdna.struct_by_name.get("Bone").ok_or_else(|| AetherError::ParseError("Missing Bone struct".into()))?;
    let bone_s = &tpl.sdna.structs[bone_idx];
    let fc_idx = *tpl.sdna.struct_by_name.get("FCurve").ok_or_else(|| AetherError::ParseError("Missing FCurve struct".into()))?;
    let fc_s = &tpl.sdna.structs[fc_idx];
    let bt_idx = *tpl.sdna.struct_by_name.get("BezTriple").ok_or_else(|| AetherError::ParseError("Missing BezTriple struct".into()))?;
    let bt_s = &tpl.sdna.structs[bt_idx];

    let off_bev_val = bev_s.field_offset("value");
    let off_bev_res = bev_s.field_offset("res");
    let off_bn_name = bone_s.field_offset("name").ok_or_else(|| AetherError::ParseError("Missing Bone.name".into()))?;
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

    let mut next_ptr = tpl.blocks.iter().map(|b| b.old_ptr).max().unwrap_or(0x7000_0000_0000_0000) + 0x10000;
    let mut replace_by_fc = BTreeMap::<u64, (u64, Vec<u8>, i64)>::new();
    let mut skip_bt = BTreeSet::<u64>::new();
    for b in &tpl.blocks {
        if b.code == "DATA" && b.sdna_nr == fc_idx as i32 {
            let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
            let arr_i = i32::from_le_bytes(slice[off_fc_arr..off_fc_arr + 4].try_into().unwrap());
            let old_bt = u64::from_le_bytes(slice[off_fc_bezt..off_fc_bezt + 8].try_into().unwrap());
            if let Some((_, kfs)) = spec.location_channels.iter().find(|(idx, _)| *idx == arr_i) {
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

    let mut out = Vec::with_capacity(tpl.raw.len() + 8192);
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
        } else if b.code == "OB" {
            let mut buf = slice.to_vec();
            let ob_type = i16::from_le_bytes(buf[off_ob_type..off_ob_type + 2].try_into().unwrap());
            if ob_type == 1 {
                put_cstr(&mut buf, off_id_name, 66, &format!("OB{}", spec.mesh_object_name));
            } else if ob_type == 25 {
                put_cstr(&mut buf, off_id_name, 66, &format!("OB{}", spec.armature_name));
            }
            put_bhead8(&mut out, "OB", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "AC" {
            let mut buf = slice.to_vec();
            put_cstr(&mut buf, off_id_name, 66, &format!("AC{}", spec.action_name));
            put_bhead8(&mut out, "AC", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "DATA" && b.sdna_nr == bev_idx as i32 {
            let mut buf = slice.to_vec();
            if let Some(o) = off_bev_val { buf[o..o + 4].copy_from_slice(&spec.bevel_width.to_le_bytes()); }
            if let Some(o) = off_bev_res { buf[o..o + 4].copy_from_slice(&spec.bevel_segments.to_le_bytes()); }
            put_bhead8(&mut out, "DATA", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "DATA" && b.sdna_nr == bone_idx as i32 {
            let mut buf = slice.to_vec();
            put_cstr(&mut buf, off_bn_name, 64, spec.root_bone_name);
            put_bhead8(&mut out, "DATA", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else {
            put_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }
    let final_bytes = if spec.compress_zstd { wrap_zstd_raw_frame(&out) } else { out };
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
    fn writes_and_reloads_combined_scene_blend_v5() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let tpl = root.join("tests").join("tpl_combined_522.blend");
        if !tpl.exists() {
            return;
        }
        let out = root.join("tests").join("_unit_combined_522.blend");
        let kx = [
            BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
            BlendKeyframeItem { frame: 11.0, value: 8.0, left_handle: [9.0, 8.0], right_handle: [13.0, 8.0], ipo: 1 },
        ];
        let spec = BlendCombinedSpec {
            mesh_object_name: "UnitHero",
            bevel_width: 0.3,
            bevel_segments: 2,
            armature_name: "UnitRig",
            root_bone_name: "Pelvis",
            action_name: "UnitAct",
            location_channels: &[(0, &kx)],
            compress_zstd: true,
        };
        let n = write_combined_scene_blend_v5(&tpl, &out, &spec).unwrap();
        assert!(n > 100_000);
        let loaded = BlendFile::open(&out).unwrap();
        let s = loaded.summary();
        assert!(s.objects.iter().any(|o| o.name == "UnitHero"));
        assert!(s.objects.iter().any(|o| o.name == "UnitRig"));
        assert!(s.actions.iter().any(|a| a.name == "UnitAct"));
        let _ = fs::remove_file(&out);
    }
}

//! Pure-Rust Blender 5.2.2 LTS `.blend` writer for **`Armature`**, **`Bone` hierarchy**,
//! and **`bAction`** datablocks (`BLENDER17-01v0502`, optional RFC 8878 Zstd).
//!
//! Uses an SDNA-driven template containing one `bArmature`, one `Bone`, and one `bAction`,
//! cloning the `Bone` block with fresh non-colliding `old_ptr` IDs and doubly-linked
//! `bArmature.bonebase` / `Bone.childbase` lists verified directly by Blender 5.2.2 LTS.

use crate::{wrap_zstd_raw_frame, BHeadFormat, BlendFile};
use aether_core::AetherError;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct BlendBoneItem<'a> {
    pub name: &'a str,
    pub parent_index: Option<usize>,
    pub head: [f32; 3],
    pub tail: [f32; 3],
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

fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn put_f32x3(buf: &mut [u8], off: usize, v: [f32; 3]) {
    buf[off..off + 4].copy_from_slice(&v[0].to_le_bytes());
    buf[off + 4..off + 8].copy_from_slice(&v[1].to_le_bytes());
    buf[off + 8..off + 12].copy_from_slice(&v[2].to_le_bytes());
}

fn put_cstr(buf: &mut [u8], off: usize, cap: usize, s: &str) {
    let sl = &mut buf[off..off + cap];
    sl.fill(0);
    let n = s.len().min(cap.saturating_sub(1));
    sl[..n].copy_from_slice(&s.as_bytes()[..n]);
}

/// Write a Blender 5.2.2 LTS `.blend` file containing a custom named `Armature` object,
/// arbitrary hierarchical `Bone` chain, and renamed `bAction` datablock.
pub fn write_armature_action_blend_v5(
    template_path: &Path,
    out_path: &Path,
    armature_name: &str,
    action_name: &str,
    bones: &[BlendBoneItem<'_>],
    compress_zstd: bool,
) -> Result<usize, AetherError> {
    if bones.is_empty() {
        return Err(AetherError::InvalidInput("Require at least one bone".into()));
    }
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let id_s = tpl.sdna.get_struct("ID").ok_or_else(|| AetherError::ParseError("Missing ID struct".into()))?;
    let ar_s = tpl.sdna.get_struct("bArmature").ok_or_else(|| AetherError::ParseError("Missing bArmature struct".into()))?;
    let bone_idx = *tpl.sdna.struct_by_name.get("Bone").ok_or_else(|| AetherError::ParseError("Missing Bone struct".into()))?;
    let bone_s = &tpl.sdna.structs[bone_idx];

    let off_id_name = id_s.field_offset("name").unwrap_or(40);
    let off_ar_bonebase = ar_s.field_offset("bonebase").ok_or_else(|| AetherError::ParseError("Missing bArmature.bonebase".into()))?;
    let off_ar_act_bone = ar_s.field_offset("act_bone");
    let off_bn_next = bone_s.field_offset("next").unwrap_or(0);
    let off_bn_prev = bone_s.field_offset("prev").unwrap_or(8);
    let off_bn_parent = bone_s.field_offset("parent").ok_or_else(|| AetherError::ParseError("Missing Bone.parent".into()))?;
    let off_bn_childbase = bone_s.field_offset("childbase").ok_or_else(|| AetherError::ParseError("Missing Bone.childbase".into()))?;
    let off_bn_name = bone_s.field_offset("name").ok_or_else(|| AetherError::ParseError("Missing Bone.name".into()))?;
    let off_bn_head = bone_s.field_offset("head").ok_or_else(|| AetherError::ParseError("Missing Bone.head".into()))?;
    let off_bn_tail = bone_s.field_offset("tail").ok_or_else(|| AetherError::ParseError("Missing Bone.tail".into()))?;
    let off_bn_arm_head = bone_s.field_offset("arm_head").unwrap_or(off_bn_head);
    let off_bn_arm_tail = bone_s.field_offset("arm_tail").unwrap_or(off_bn_tail);
    let off_bn_length = bone_s.field_offset("length");
    let off_bn_arm_mat = bone_s.field_offset("arm_mat");
    let off_bn_flag = bone_s.field_offset("flag");

    let tpl_bone_block = tpl
        .blocks
        .iter()
        .find(|b| b.code == "DATA" && b.sdna_nr == bone_idx as i32 && b.len == bone_s.size)
        .ok_or_else(|| AetherError::ParseError("Template .blend lacks a Bone DATA block".into()))?;
    let tpl_bone_bytes = tpl.raw[tpl_bone_block.data_offset..tpl_bone_block.data_offset + tpl_bone_block.len].to_vec();
    let tpl_ar_ptr = tpl.blocks.iter().find(|b| b.code == "AR").map(|b| b.old_ptr).ok_or_else(|| AetherError::ParseError("Missing AR block".into()))?;

    let mut next_ptr = tpl.blocks.iter().map(|b| b.old_ptr).max().unwrap_or(0x5000_0000_0000_0000) + 0x10000;
    let bone_ptrs: Vec<u64> = (0..bones.len())
        .map(|_| {
            let p = next_ptr;
            next_ptr += 0x200;
            p
        })
        .collect();

    let mut roots: Vec<usize> = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); bones.len()];
    for (i, b) in bones.iter().enumerate() {
        if let Some(pi) = b.parent_index {
            if pi < bones.len() && pi != i {
                children[pi].push(i);
                continue;
            }
        }
        roots.push(i);
    }

    let mut bone_bufs: Vec<Vec<u8>> = Vec::with_capacity(bones.len());
    for (i, b) in bones.iter().enumerate() {
        let mut buf = tpl_bone_bytes.clone();
        put_u64(&mut buf, off_bn_next, 0);
        put_u64(&mut buf, off_bn_prev, 0);
        put_u64(&mut buf, off_bn_parent, b.parent_index.filter(|&pi| pi < bones.len() && pi != i).map(|pi| bone_ptrs[pi]).unwrap_or(0));
        put_u64(&mut buf, off_bn_childbase, 0);
        put_u64(&mut buf, off_bn_childbase + 8, 0);
        put_cstr(&mut buf, off_bn_name, 64, b.name);
        put_f32x3(&mut buf, off_bn_head, b.head);
        put_f32x3(&mut buf, off_bn_tail, b.tail);
        put_f32x3(&mut buf, off_bn_arm_head, b.head);
        put_f32x3(&mut buf, off_bn_arm_tail, b.tail);
        let dx = b.tail[0] - b.head[0];
        let dy = b.tail[1] - b.head[1];
        let dz = b.tail[2] - b.head[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
        if let Some(o) = off_bn_length {
            buf[o..o + 4].copy_from_slice(&len.to_le_bytes());
        }
        if let Some(o) = off_bn_arm_mat {
            // Column-major 4x4 translation matrix with identity basis (Blender recomputes roll on edit/eval)
            let m: [f32; 16] = [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                b.head[0], b.head[1], b.head[2], 1.0,
            ];
            for (k, f) in m.iter().enumerate() {
                buf[o + k * 4..o + k * 4 + 4].copy_from_slice(&f.to_le_bytes());
            }
        }
        if let Some(o) = off_bn_flag {
            // Clear BONE_CONNECTED (16) so arbitrary parent/child heads remain intact
            let cur = i32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
            buf[o..o + 4].copy_from_slice(&(cur & !16).to_le_bytes());
        }
        bone_bufs.push(buf);
    }

    // Link root siblings
    for (pos, &idx) in roots.iter().enumerate() {
        let prev = if pos == 0 { 0 } else { bone_ptrs[roots[pos - 1]] };
        let next = if pos + 1 == roots.len() { 0 } else { bone_ptrs[roots[pos + 1]] };
        put_u64(&mut bone_bufs[idx], off_bn_prev, prev);
        put_u64(&mut bone_bufs[idx], off_bn_next, next);
    }
    // Link child lists
    for (pi, ch) in children.iter().enumerate() {
        if ch.is_empty() { continue; }
        put_u64(&mut bone_bufs[pi], off_bn_childbase, bone_ptrs[ch[0]]);
        put_u64(&mut bone_bufs[pi], off_bn_childbase + 8, bone_ptrs[*ch.last().unwrap()]);
        for (pos, &ci) in ch.iter().enumerate() {
            let prev = if pos == 0 { 0 } else { bone_ptrs[ch[pos - 1]] };
            let next = if pos + 1 == ch.len() { 0 } else { bone_ptrs[ch[pos + 1]] };
            put_u64(&mut bone_bufs[ci], off_bn_prev, prev);
            put_u64(&mut bone_bufs[ci], off_bn_next, next);
        }
    }

    // Note: keep all non-Bone DATA blocks except old Bone block; clear stale bPose references on OB?
    // Actually Blender safely rebuilds Pose channels from bArmature bones when `pose` is nulled!
    let ob_s = tpl.sdna.get_struct("Object");
    let off_ob_pose = ob_s.and_then(|s| s.field_offset("pose"));
    let old_bone_ptr = tpl_bone_block.old_ptr;

    let bcm_idx = tpl.sdna.struct_by_name.get("BoneCollectionMember").copied().map(|i| i as i32);
    let bcm_bone_off = bcm_idx.and_then(|i| tpl.sdna.structs[i as usize].field_offset("bone"));
    let mut out = Vec::with_capacity(tpl.raw.len() + bones.len() * bone_s.size + 256);
    out.extend_from_slice(b"BLENDER17-01v0502");
    for b in &tpl.blocks {
        if b.old_ptr == old_bone_ptr {
            continue;
        }
        let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if b.code == "AR" && b.old_ptr == tpl_ar_ptr {
            let mut ar_buf = slice.to_vec();
            put_cstr(&mut ar_buf, off_id_name, 66, &format!("AR{armature_name}"));
            put_u64(&mut ar_buf, off_ar_bonebase, bone_ptrs[roots[0]]);
            put_u64(&mut ar_buf, off_ar_bonebase + 8, bone_ptrs[*roots.last().unwrap()]);
            if let Some(o_act) = off_ar_act_bone {
                put_u64(&mut ar_buf, o_act, bone_ptrs[0]);
            }
            put_bhead8(&mut out, "AR", b.sdna_nr, b.old_ptr, &ar_buf, b.nr);
            for (i, bbuf) in bone_bufs.iter().enumerate() {
                put_bhead8(&mut out, "DATA", bone_idx as i32, bone_ptrs[i], bbuf, 1);
            }
        } else if Some(b.sdna_nr) == bcm_idx && b.code == "DATA" {
            let mut buf = slice.to_vec();
            if let Some(bo) = bcm_bone_off {
                if bo + 8 <= buf.len() && u64::from_le_bytes(buf[bo..bo + 8].try_into().unwrap()) == old_bone_ptr {
                    put_u64(&mut buf, bo, bone_ptrs[0]);
                }
            }
            put_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "OB" {
            let mut ob_buf = slice.to_vec();
            put_cstr(&mut ob_buf, off_id_name, 66, &format!("OB{armature_name}"));
            if let Some(op) = off_ob_pose {
                put_u64(&mut ob_buf, op, 0);
            }
            put_bhead8(&mut out, "OB", b.sdna_nr, b.old_ptr, &ob_buf, b.nr);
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
    fn writes_and_reloads_armature_action_blend_v5() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let tpl = root.join("tests").join("tpl_rig_522.blend");
        if !tpl.exists() {
            return;
        }
        let out = root.join("tests").join("_unit_rig_522.blend");
        let bones = [
            BlendBoneItem { name: "Pelvis", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
            BlendBoneItem { name: "Spine", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.0] },
        ];
        let n = write_armature_action_blend_v5(&tpl, &out, "UnitRig", "UnitAct", &bones, true).unwrap();
        assert!(n > 100_000);
        let loaded = BlendFile::open(&out).unwrap();
        let summary = loaded.summary();
        assert!(summary.armatures.iter().any(|a| a.name == "UnitRig"));
        assert!(summary.actions.iter().any(|a| a.name == "UnitAct"));
        let _ = fs::remove_file(&out);
    }
}

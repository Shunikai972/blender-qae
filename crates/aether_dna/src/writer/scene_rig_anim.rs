//! Wave 99 standalone template-free Blender 5.2.2 LTS `.blend` extensions for
//! **`bArmature` + `Bone` hierarchy**, layered/slotted **`bAction` (`ActionLayer`,
//! `ActionStrip`, `ActionStripKeyframeData`, `ActionChannelbag`, `ActionSlot`, `FCurve`,
//! `BezTriple`, `AnimData`)**, and mesh **`Key` / `KeyBlock` ShapeKeys**.

use super::*;
use crate::{BlendBoneItem, BlendKeyframeItem, SdnaSchema};

pub const ID_OB: i16 = 0x424F; // MAKE_ID2('O', 'B')
const SLOT_HANDLE_BASE: i32 = 0x3762_7bf5;

#[derive(Debug, Clone)]
pub struct BlendArmatureSpec<'a> {
    pub name: &'a str,
    pub transform: Transform,
    pub parent: Option<&'a str>,
    pub collection: Option<&'a str>,
    pub bones: &'a [BlendBoneItem<'a>],
    pub pose: &'a [super::ext101::BlendPoseChannelSpec<'a>],
}

#[derive(Debug, Clone)]
pub struct BlendFCurveSpec<'a> {
    pub rna_path: &'a str,
    pub array_index: i32,
    pub keyframes: &'a [BlendKeyframeItem],
}

#[derive(Debug, Clone)]
pub struct BlendActionSpec<'a> {
    pub name: &'a str,
    /// Target object name (must exist in `meshes`, `cameras`, `lights`, or `armatures`).
    pub target_object: &'a str,
    pub fcurves: &'a [BlendFCurveSpec<'a>],
}

fn put_cstr(buf: &mut [u8], off: usize, cap: usize, s: &str) {
    let sl = &mut buf[off..off + cap];
    sl.fill(0);
    let n = s.len().min(cap.saturating_sub(1));
    sl[..n].copy_from_slice(&s.as_bytes()[..n]);
}

fn put_ptr_array(out: &mut Vec<u8>, ptr: u64, items: &[u64]) {
    let mut raw = Vec::with_capacity(items.len() * 8);
    for &p in items {
        raw.extend_from_slice(&p.to_le_bytes());
    }
    write_large_bhead8(out, "DATA", 0, ptr, &raw, 1);
}

/// Emit a standalone `KE` (`Key`) ID block + doubly-linked `KeyBlock` list + float3 coord arrays
/// for a mesh that carries `shape_keys`.
pub(super) fn emit_mesh_shapekeys(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    mesh: &Mesh,
    mesh_ptr: u64,
    key_ptr: u64,
    alloc: &mut impl FnMut() -> u64,
) -> Result<(), AetherError> {
    if mesh.shape_keys.is_empty() {
        return Ok(());
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let nv = mesh.vertices.len();
    // Blender always requires Basis as first KeyBlock (`refkey = block.first`).
    let mut entries: Vec<(&str, f32, Vec<[f32; 3]>)> = Vec::with_capacity(mesh.shape_keys.len() + 1);
    let basis_pts: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| [v[0] as f32, v[1] as f32, v[2] as f32]).collect();
    entries.push(("Basis", 0.0, basis_pts));
    for sk in &mesh.shape_keys {
        if sk.name == "Basis" {
            continue;
        }
        let pts: Vec<[f32; 3]> = mesh
            .vertices
            .iter()
            .enumerate()
            .map(|(vi, v)| {
                let d = sk.offsets.get(vi).copied().unwrap_or([0.0; 3]);
                [(v[0] + d[0]) as f32, (v[1] + d[1]) as f32, (v[2] + d[2]) as f32]
            })
            .collect();
        entries.push((sk.name.as_str(), sk.value, pts));
    }

    let kb_ptrs: Vec<u64> = entries.iter().map(|_| alloc()).collect();
    let data_ptrs: Vec<u64> = entries.iter().map(|_| alloc()).collect();

    let mut key = blank("Key");
    write_id_name(&mut key, off("ID", "name"), "KE", "Key");
    write_i32_at(&mut key, off("ID", "us"), 1);
    write_u64_at(&mut key, off("Key", "refkey"), kb_ptrs[0]);
    write_u64_at(&mut key, off("Key", "from"), mesh_ptr);
    let el = off("Key", "elemstr");
    key[el] = 3; // KEYELEM_FLOAT_LEN_COORD
    key[el + 1] = 4; // IPO_FLOAT
    write_i32_at(&mut key, off("Key", "elemsize"), 12);
    write_i32_at(&mut key, off("Key", "totkey"), entries.len() as i32);
    key[off("Key", "type")] = 1; // KEY_RELATIVE
    write_i32_at(&mut key, off("Key", "uidgen"), entries.len() as i32 + 1);
    write_u64_at(&mut key, off("Key", "block"), kb_ptrs[0]);
    write_u64_at(&mut key, off("Key", "block") + 8, *kb_ptrs.last().unwrap());
    write_large_bhead8(out, "KE", idx("Key"), key_ptr, &key, 1);

    for (i, (name, curval, pts)) in entries.iter().enumerate() {
        let mut kb = blank("KeyBlock");
        if i > 0 { write_u64_at(&mut kb, off("KeyBlock", "prev"), kb_ptrs[i - 1]); }
        if let Some(&nx) = kb_ptrs.get(i + 1) { write_u64_at(&mut kb, off("KeyBlock", "next"), nx); }
        write_f32_at(&mut kb, off("KeyBlock", "pos"), i as f32 * 0.1);
        write_f32_at(&mut kb, off("KeyBlock", "curval"), *curval);
        write_i32_at(&mut kb, off("KeyBlock", "totelem"), nv as i32);
        write_i32_at(&mut kb, off("KeyBlock", "uid"), i as i32 + 1);
        write_u64_at(&mut kb, off("KeyBlock", "data"), data_ptrs[i]);
        put_cstr(&mut kb, off("KeyBlock", "name"), 64, name);
        write_f32_at(&mut kb, off("KeyBlock", "slidermin"), 0.0);
        write_f32_at(&mut kb, off("KeyBlock", "slidermax"), 1.0);
        write_large_bhead8(out, "DATA", idx("KeyBlock"), kb_ptrs[i], &kb, 1);

        let mut raw = Vec::with_capacity(nv * 12);
        for p in pts {
            for f in p { raw.extend_from_slice(&f.to_le_bytes()); }
        }
        write_large_bhead8(out, "DATA", 0, data_ptrs[i], &raw, 1);
    }
    Ok(())
}

/// Emit a standalone `AR` (`bArmature`) ID block + doubly-linked `Bone` hierarchy blocks.
pub(super) fn emit_armature_data(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    spec: &BlendArmatureSpec<'_>,
    ar_ptr: u64,
    alloc: &mut impl FnMut() -> u64,
) -> Result<(), AetherError> {
    if spec.bones.is_empty() {
        return Err(AetherError::InvalidInput(format!("Armature '{}' must have >= 1 bone", spec.name)));
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let bone_ptrs: Vec<u64> = spec.bones.iter().map(|_| alloc()).collect();
    let mut roots = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); spec.bones.len()];
    for (i, b) in spec.bones.iter().enumerate() {
        if let Some(pi) = b.parent_index.filter(|&pi| pi < spec.bones.len() && pi != i) {
            children[pi].push(i);
        } else {
            roots.push(i);
        }
    }

    let mut bufs: Vec<Vec<u8>> = spec
        .bones
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut buf = blank("Bone");
            let par_ptr = b.parent_index.filter(|&pi| pi < spec.bones.len() && pi != i).map(|pi| bone_ptrs[pi]).unwrap_or(0);
            write_u64_at(&mut buf, off("Bone", "parent"), par_ptr);
            put_cstr(&mut buf, off("Bone", "name"), 64, b.name);
            write_f32x3_at(&mut buf, off("Bone", "head"), [b.head[0] as f64, b.head[1] as f64, b.head[2] as f64]);
            write_f32x3_at(&mut buf, off("Bone", "tail"), [b.tail[0] as f64, b.tail[1] as f64, b.tail[2] as f64]);
            write_f32x3_at(&mut buf, off("Bone", "arm_head"), [b.head[0] as f64, b.head[1] as f64, b.head[2] as f64]);
            write_f32x3_at(&mut buf, off("Bone", "arm_tail"), [b.tail[0] as f64, b.tail[1] as f64, b.tail[2] as f64]);
            let dx = b.tail[0] - b.head[0];
            let dy = b.tail[1] - b.head[1];
            let dz = b.tail[2] - b.head[2];
            let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
            if let Some(o) = schema.field_path_offset("Bone", "length") { write_f32_at(&mut buf, o, len); }
            if let Some(o) = schema.field_path_offset("Bone", "xwidth") { write_f32_at(&mut buf, o, 0.1); }
            if let Some(o) = schema.field_path_offset("Bone", "zwidth") { write_f32_at(&mut buf, o, 0.1); }
            if let Some(o) = schema.field_path_offset("Bone", "rad_head") { write_f32_at(&mut buf, o, 0.1); }
            if let Some(o) = schema.field_path_offset("Bone", "rad_tail") { write_f32_at(&mut buf, o, 0.05); }
            if let Some(o) = schema.field_path_offset("Bone", "segments") { write_i16_at(&mut buf, o, 1); }
            if let Some(o) = schema.field_path_offset("Bone", "scale_in") { write_f32x3_at(&mut buf, o, [1.0; 3]); }
            if let Some(o) = schema.field_path_offset("Bone", "scale_out") { write_f32x3_at(&mut buf, o, [1.0; 3]); }
            if let Some(o) = schema.field_path_offset("Bone", "bone_mat") {
                for k in 0..3 { write_f32_at(&mut buf, o + (k * 4) * 4, 1.0); }
            }
            if let Some(o) = schema.field_path_offset("Bone", "arm_mat") {
                for k in 0..4 { write_f32_at(&mut buf, o + (k * 5) * 4, 1.0); }
                write_f32x3_at(&mut buf, o + 12 * 4, [b.head[0] as f64, b.head[1] as f64, b.head[2] as f64]);
            }
            buf
        })
        .collect();

    for (pos, &bi) in roots.iter().enumerate() {
        if pos > 0 { write_u64_at(&mut bufs[bi], off("Bone", "prev"), bone_ptrs[roots[pos - 1]]); }
        if pos + 1 < roots.len() { write_u64_at(&mut bufs[bi], off("Bone", "next"), bone_ptrs[roots[pos + 1]]); }
    }
    for (pi, ch) in children.iter().enumerate() {
        if ch.is_empty() { continue; }
        write_u64_at(&mut bufs[pi], off("Bone", "childbase"), bone_ptrs[ch[0]]);
        write_u64_at(&mut bufs[pi], off("Bone", "childbase") + 8, bone_ptrs[*ch.last().unwrap()]);
        for (pos, &ci) in ch.iter().enumerate() {
            if pos > 0 { write_u64_at(&mut bufs[ci], off("Bone", "prev"), bone_ptrs[ch[pos - 1]]); }
            if pos + 1 < ch.len() { write_u64_at(&mut bufs[ci], off("Bone", "next"), bone_ptrs[ch[pos + 1]]); }
        }
    }

    let mut ar = blank("bArmature");
    IdNameField::from_schema(schema).write(&mut ar, b"AR", spec.name)?;
    write_i32_at(&mut ar, off("ID", "us"), 1);
    write_u64_at(&mut ar, off("bArmature", "bonebase"), bone_ptrs[roots[0]]);
    write_u64_at(&mut ar, off("bArmature", "bonebase") + 8, bone_ptrs[*roots.last().unwrap()]);
    write_u64_at(&mut ar, off("bArmature", "act_bone"), bone_ptrs[0]);
    write_large_bhead8(out, "AR", idx("bArmature"), ar_ptr, &ar, 1);
    for (i, buf) in bufs.iter().enumerate() {
        write_large_bhead8(out, "DATA", idx("Bone"), bone_ptrs[i], buf, 1);
    }
    Ok(())
}

/// Emit an `AnimData` block attached to an `Object` pointing at a layered Blender 5.2.2 `bAction`.
pub(super) fn emit_object_animdata(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    adt_ptr: u64,
    ac_ptr: u64,
    slot_handle: i32,
    slot_ident: &str,
) {
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };
    let mut adt = vec![0u8; schema.structs[idx("AnimData") as usize].size];
    write_u64_at(&mut adt, off("AnimData", "action"), ac_ptr);
    write_i32_at(&mut adt, off("AnimData", "slot_handle"), slot_handle);
    let slot_name_field = schema.get_struct("AnimData").and_then(|s| s.field("slot_name").or_else(|| s.field("last_slot_identifier")))
        .expect("Missing SDNA AnimData.slot_name");
    let cap = slot_name_field.size.min(adt.len() - slot_name_field.offset);
    put_cstr(&mut adt, slot_name_field.offset, cap, slot_ident);
    write_large_bhead8(out, "DATA", idx("AnimData"), adt_ptr, &adt, 1);
}

/// Emit a standalone Blender 5.2.2 LTS layered/slotted `bAction` ID block with arbitrary `FCurve`s.
pub(super) fn emit_layered_action(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    spec: &BlendActionSpec<'_>,
    ac_ptr: u64,
    slot_handle: i32,
    slot_ident: &str,
    alloc: &mut impl FnMut() -> u64,
) -> Result<(), AetherError> {
    if spec.fcurves.is_empty() {
        return Err(AetherError::InvalidInput(format!("Action '{}' must have >= 1 FCurve", spec.name)));
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let layer_arr_ptr = alloc();
    let layer_ptr = alloc();
    let strip_arr_ptr = alloc();
    let strip_ptr = alloc();
    let skd_arr_ptr = alloc();
    let skd_ptr = alloc();
    let cb_arr_ptr = alloc();
    let cb_ptr = alloc();
    let slot_arr_ptr = alloc();
    let slot_ptr = alloc();
    let fc_arr_ptr = alloc();
    let fc_ptrs: Vec<u64> = spec.fcurves.iter().map(|_| alloc()).collect();
    let cb_name = if schema.struct_by_name.contains_key("ActionChannelBag") { "ActionChannelBag" } else { "ActionChannelbag" };

    // bAction header
    let mut ac = blank("bAction");
    IdNameField::from_schema(schema).write(&mut ac, b"AC", spec.name)?;
    write_i32_at(&mut ac, off("ID", "us"), 1);
    write_u64_at(&mut ac, off("bAction", "layer_array"), layer_arr_ptr);
    write_i32_at(&mut ac, off("bAction", "layer_array_num"), 1);
    write_i32_at(&mut ac, off("bAction", "layer_active_index"), 0);
    write_u64_at(&mut ac, off("bAction", "slot_array"), slot_arr_ptr);
    write_i32_at(&mut ac, off("bAction", "slot_array_num"), 1);
    write_i32_at(&mut ac, off("bAction", "last_slot_handle"), slot_handle);
    write_u64_at(&mut ac, off("bAction", "strip_keyframe_data_array"), skd_arr_ptr);
    write_i32_at(&mut ac, off("bAction", "strip_keyframe_data_array_num"), 1);
    write_i32_at(&mut ac, off("bAction", "idroot"), ID_OB as i32);
    write_large_bhead8(out, "AC", idx("bAction"), ac_ptr, &ac, 1);

    // Slot
    put_ptr_array(out, slot_arr_ptr, &[slot_ptr]);
    let mut slot = blank("ActionSlot");
    let ident_f = schema.get_struct("ActionSlot").and_then(|s| s.field("name").or_else(|| s.field("identifier"))).expect("Missing SDNA ActionSlot.name");
    let cap = ident_f.size.min(slot.len() - ident_f.offset);
    put_cstr(&mut slot, ident_f.offset, cap, slot_ident);
    write_i16_at(&mut slot, off("ActionSlot", "idtype"), ID_OB);
    write_i32_at(&mut slot, off("ActionSlot", "handle"), slot_handle);
    write_large_bhead8(out, "DATA", idx("ActionSlot"), slot_ptr, &slot, 1);

    // Layer -> Strip
    put_ptr_array(out, layer_arr_ptr, &[layer_ptr]);
    let mut layer = blank("ActionLayer");
    put_cstr(&mut layer, off("ActionLayer", "name"), 64, "Layer");
    write_f32_at(&mut layer, off("ActionLayer", "influence"), 1.0);
    write_u64_at(&mut layer, off("ActionLayer", "strip_array"), strip_arr_ptr);
    write_i32_at(&mut layer, off("ActionLayer", "strip_array_num"), 1);
    write_large_bhead8(out, "DATA", idx("ActionLayer"), layer_ptr, &layer, 1);

    put_ptr_array(out, strip_arr_ptr, &[strip_ptr]);
    let mut strip = blank("ActionStrip");
    strip[off("ActionStrip", "strip_type")] = 0; // Keyframe
    write_i32_at(&mut strip, off("ActionStrip", "data_index"), 0);
    write_f32_at(&mut strip, off("ActionStrip", "frame_start"), f32::NEG_INFINITY);
    write_f32_at(&mut strip, off("ActionStrip", "frame_end"), f32::INFINITY);
    write_large_bhead8(out, "DATA", idx("ActionStrip"), strip_ptr, &strip, 1);

    // StripKeyframeData -> Channelbag -> FCurve[]
    put_ptr_array(out, skd_arr_ptr, &[skd_ptr]);
    let mut skd = blank("ActionStripKeyframeData");
    write_u64_at(&mut skd, off("ActionStripKeyframeData", "channelbag_array"), cb_arr_ptr);
    write_i32_at(&mut skd, off("ActionStripKeyframeData", "channelbag_array_num"), 1);
    write_large_bhead8(out, "DATA", idx("ActionStripKeyframeData"), skd_ptr, &skd, 1);

    put_ptr_array(out, cb_arr_ptr, &[cb_ptr]);
    let mut cb = blank(cb_name);
    write_i32_at(&mut cb, off(cb_name, "slot_handle"), slot_handle);
    write_u64_at(&mut cb, off(cb_name, "fcurve_array"), fc_arr_ptr);
    write_i32_at(&mut cb, off(cb_name, "fcurve_array_num"), spec.fcurves.len() as i32);
    write_large_bhead8(out, "DATA", idx(cb_name), cb_ptr, &cb, 1);

    put_ptr_array(out, fc_arr_ptr, &fc_ptrs);
    let bt_size = schema.structs[idx("BezTriple") as usize].size;
    let off_bt_vec = off("BezTriple", "vec");
    let off_bt_ipo = off("BezTriple", "ipo");
    for (fc_spec, &fc_ptr) in spec.fcurves.iter().zip(&fc_ptrs) {
        if fc_spec.keyframes.is_empty() {
            return Err(AetherError::InvalidInput(format!("FCurve '{}' cannot be empty", fc_spec.rna_path)));
        }
        let bt_ptr = alloc();
        let path_ptr = alloc();
        let mut fc = blank("FCurve");
        write_u64_at(&mut fc, off("FCurve", "bezt"), bt_ptr);
        write_i32_at(&mut fc, off("FCurve", "totvert"), fc_spec.keyframes.len() as i32);
        write_i32_at(&mut fc, off("FCurve", "array_index"), fc_spec.array_index);
        write_u64_at(&mut fc, off("FCurve", "rna_path"), path_ptr);
        write_i16_at(&mut fc, off("FCurve", "flag"), 1); // FCURVE_VISIBLE
        write_large_bhead8(out, "DATA", idx("FCurve"), fc_ptr, &fc, 1);

        let mut bt_bytes = Vec::with_capacity(bt_size * fc_spec.keyframes.len());
        for kf in fc_spec.keyframes {
            let mut rec = vec![0u8; bt_size];
            let v9 = [
                kf.left_handle[0], kf.left_handle[1], 0.0,
                kf.frame, kf.value, 0.0,
                kf.right_handle[0], kf.right_handle[1], 0.0,
            ];
            for (k, f) in v9.iter().enumerate() {
                rec[off_bt_vec + k * 4..off_bt_vec + k * 4 + 4].copy_from_slice(&f.to_le_bytes());
            }
            rec[off_bt_ipo] = kf.ipo;
            bt_bytes.extend_from_slice(&rec);
        }
        write_large_bhead8(out, "DATA", idx("BezTriple"), bt_ptr, &bt_bytes, fc_spec.keyframes.len() as i64);

        let mut path_c = fc_spec.rna_path.as_bytes().to_vec();
        path_c.push(0);
        write_large_bhead8(out, "DATA", 0, path_ptr, &path_c, 1);
    }
    Ok(())
}

pub(super) fn slot_handle_for(index: usize) -> i32 {
    SLOT_HANDLE_BASE.wrapping_add(index as i32 + 1)
}

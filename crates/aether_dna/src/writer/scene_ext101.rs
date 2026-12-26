//! Wave 101 standalone template-free Blender 5.2.2 LTS `.blend` extensions:
//! - **`bConstraint`** (`bLocLimitConstraint` — `CONSTRAINT_TYPE_LOCLIMIT = 6`)
//! - **`bPose` + `bPoseChannel`** (initial pose `loc`/`eul`/`size` attached to `OB_ARMATURE`)
//! - **`bNodeTree`** (`ShaderNodeTree` attached to `Material.nodetree` with
//!   `ShaderNodeBsdfPrincipled` → `ShaderNodeOutputMaterial` linked via `bNodeLink`)
//! - **`NlaTrack` + `NlaStrip`** (attached to `AnimData.nla_tracks` referencing `bAction`).

use super::*;
use crate::SdnaSchema;

#[derive(Debug, Clone)]
pub struct BlendLimitLocSpec<'a> {
    pub name: &'a str,
    pub target_object: &'a str,
    pub min: [Option<f32>; 3],
    pub max: [Option<f32>; 3],
    pub enforce: f32,
}

#[derive(Debug, Clone)]
pub struct BlendNlaStripSpec<'a> {
    pub track_name: &'a str,
    pub strip_name: &'a str,
    pub target_object: &'a str,
    pub action_name: &'a str,
    pub frame_start: f32,
    pub frame_end: f32,
    pub act_start: f32,
    pub act_end: f32,
    pub scale: f32,
    pub repeat: f32,
    pub influence: f32,
}

#[derive(Debug, Clone)]
pub struct BlendPoseChannelSpec<'a> {
    pub bone_name: &'a str,
    pub loc: [f32; 3],
    pub eul: [f32; 3],
    pub size: [f32; 3],
}

fn put_cstr(buf: &mut [u8], off: usize, cap: usize, s: &str) {
    let sl = &mut buf[off..off + cap];
    sl.fill(0);
    let n = s.len().min(cap.saturating_sub(1));
    sl[..n].copy_from_slice(&s.as_bytes()[..n]);
}

/// Emit a doubly-linked `Object.constraints` list containing `bLocLimitConstraint` entries.
/// Returns `(head_ptr, tail_ptr, Vec<(sdna_nr, ptr, bytes)>)`.
pub(super) fn build_constraint_blocks(
    schema: &SdnaSchema,
    items: &[&BlendLimitLocSpec<'_>],
    alloc: &mut impl FnMut() -> u64,
) -> (u64, u64, Vec<(i32, u64, Vec<u8>)>) {
    if items.is_empty() {
        return (0, 0, Vec::new());
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let c_ptrs: Vec<u64> = items.iter().map(|_| alloc()).collect();
    let mut blocks = Vec::with_capacity(items.len() * 2);
    for (i, item) in items.iter().enumerate() {
        let d_ptr = alloc();
        let mut d = blank("bLocLimitConstraint");
        let mut flags = 0i16;
        let mins = ["xmin", "ymin", "zmin"];
        let maxs = ["xmax", "ymax", "zmax"];
        for k in 0..3 {
            if let Some(v) = item.min[k] {
                flags |= 1 << (k * 2);
                write_f32_at(&mut d, off("bLocLimitConstraint", mins[k]), v);
            }
            if let Some(v) = item.max[k] {
                flags |= 1 << (k * 2 + 1);
                write_f32_at(&mut d, off("bLocLimitConstraint", maxs[k]), v);
            }
        }
        write_i16_at(&mut d, off("bLocLimitConstraint", "flag"), flags);

        let mut c = blank("bConstraint");
        if i > 0 { write_u64_at(&mut c, off("bConstraint", "prev"), c_ptrs[i - 1]); }
        if let Some(&nx) = c_ptrs.get(i + 1) { write_u64_at(&mut c, off("bConstraint", "next"), nx); }
        write_u64_at(&mut c, off("bConstraint", "data"), d_ptr);
        write_i16_at(&mut c, off("bConstraint", "type"), 6); // CONSTRAINT_TYPE_LOCLIMIT
        write_i16_at(&mut c, off("bConstraint", "flag"), 0);
        write_i16_at(&mut c, off("bConstraint", "ui_expand_flag"), 1);
        put_cstr(&mut c, off("bConstraint", "name"), 64, item.name);
        write_f32_at(&mut c, off("bConstraint", "enforce"), item.enforce);
        blocks.push((idx("bConstraint"), c_ptrs[i], c));
        blocks.push((idx("bLocLimitConstraint"), d_ptr, d));
    }
    (c_ptrs[0], *c_ptrs.last().unwrap(), blocks)
}

/// Emit `bPose` + doubly-linked `bPoseChannel` blocks attached to an `OB_ARMATURE`.
pub(super) fn emit_pose_blocks(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    pose_ptr: u64,
    channels: &[BlendPoseChannelSpec<'_>],
    alloc: &mut impl FnMut() -> u64,
) {
    if channels.is_empty() {
        return;
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let pc_ptrs: Vec<u64> = channels.iter().map(|_| alloc()).collect();
    let mut pose = blank("bPose");
    write_u64_at(&mut pose, off("bPose", "chanbase"), pc_ptrs[0]);
    write_u64_at(&mut pose, off("bPose", "chanbase") + 8, *pc_ptrs.last().unwrap());
    write_large_bhead8(out, "DATA", idx("bPose"), pose_ptr, &pose, 1);

    for (i, ch) in channels.iter().enumerate() {
        let mut pc = blank("bPoseChannel");
        if i > 0 { write_u64_at(&mut pc, off("bPoseChannel", "prev"), pc_ptrs[i - 1]); }
        if let Some(&nx) = pc_ptrs.get(i + 1) { write_u64_at(&mut pc, off("bPoseChannel", "next"), nx); }
        put_cstr(&mut pc, off("bPoseChannel", "name"), 64, ch.bone_name);
        write_f32x3_at(&mut pc, off("bPoseChannel", "loc"), [ch.loc[0] as f64, ch.loc[1] as f64, ch.loc[2] as f64]);
        write_f32x3_at(&mut pc, off("bPoseChannel", "eul"), [ch.eul[0] as f64, ch.eul[1] as f64, ch.eul[2] as f64]);
        write_f32x3_at(&mut pc, off("bPoseChannel", "size"), [ch.size[0] as f64, ch.size[1] as f64, ch.size[2] as f64]);
        write_f32_at(&mut pc, off("bPoseChannel", "quat"), 1.0);
        write_i16_at(&mut pc, off("bPoseChannel", "rotmode"), 1); // ROT_MODE_XYZ
        write_f32_at(&mut pc, off("bPoseChannel", "custom_scale"), 1.0);
        write_f32x3_at(&mut pc, off("bPoseChannel", "custom_scale_xyz"), [1.0; 3]);
        write_f32x3_at(&mut pc, off("bPoseChannel", "scale_in"), [1.0; 3]);
        write_f32x3_at(&mut pc, off("bPoseChannel", "scale_out"), [1.0; 3]);
        for k in 0..4 {
            write_f32_at(&mut pc, off("bPoseChannel", "chan_mat") + k * 20, 1.0);
            write_f32_at(&mut pc, off("bPoseChannel", "pose_mat") + k * 20, 1.0);
            write_f32_at(&mut pc, off("bPoseChannel", "constinv") + k * 20, 1.0);
        }
        write_large_bhead8(out, "DATA", idx("bPoseChannel"), pc_ptrs[i], &pc, 1);
    }
}

/// Emit `NlaTrack` + `NlaStrip` blocks attached to an `Object`'s `AnimData.nla_tracks`.
pub(super) fn emit_nla_blocks(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    items: &[(&BlendNlaStripSpec<'_>, u64, i32, String)],
    track_ptrs: &[u64],
    alloc: &mut impl FnMut() -> u64,
) {
    if items.is_empty() {
        return;
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    for (i, ((sp, ac_ptr, slot_h, slot_id), &t_ptr)) in items.iter().zip(track_ptrs).enumerate() {
        let s_ptr = alloc();
        let mut tr = blank("NlaTrack");
        if i > 0 { write_u64_at(&mut tr, off("NlaTrack", "prev"), track_ptrs[i - 1]); }
        if let Some(&nx) = track_ptrs.get(i + 1) { write_u64_at(&mut tr, off("NlaTrack", "next"), nx); }
        write_u64_at(&mut tr, off("NlaTrack", "strips"), s_ptr);
        write_u64_at(&mut tr, off("NlaTrack", "strips") + 8, s_ptr);
        write_i32_at(&mut tr, off("NlaTrack", "index"), i as i32);
        put_cstr(&mut tr, off("NlaTrack", "name"), 64, sp.track_name);
        write_large_bhead8(out, "DATA", idx("NlaTrack"), t_ptr, &tr, 1);

        let mut ns = blank("NlaStrip");
        write_u64_at(&mut ns, off("NlaStrip", "act"), *ac_ptr);
        write_i32_at(&mut ns, off("NlaStrip", "action_slot_handle"), *slot_h);
        if let Some(f) = schema.get_struct("NlaStrip").and_then(|s| s.field("action_slot_name")) {
            let cap = f.size.min(ns.len() - f.offset);
            put_cstr(&mut ns, f.offset, cap, slot_id);
        }
        put_cstr(&mut ns, off("NlaStrip", "name"), 64, sp.strip_name);
        // Blender recomputes strip influence unless NLASTRIP_FLAG_USR_INFLUENCE is set.
        // The API exposes an explicit influence, including a constant without FCurves.
        if sp.influence != 1.0 {
            write_i32_at(&mut ns, off("NlaStrip", "flag"), 1 << 5);
        }
        write_f32_at(&mut ns, off("NlaStrip", "influence"), sp.influence);
        write_f32_at(&mut ns, off("NlaStrip", "start"), sp.frame_start);
        write_f32_at(&mut ns, off("NlaStrip", "end"), sp.frame_end);
        write_f32_at(&mut ns, off("NlaStrip", "actstart"), sp.act_start);
        write_f32_at(&mut ns, off("NlaStrip", "actend"), sp.act_end);
        write_f32_at(&mut ns, off("NlaStrip", "repeat"), sp.repeat.max(1.0));
        write_f32_at(&mut ns, off("NlaStrip", "scale"), sp.scale.max(1e-4));
        write_i16_at(&mut ns, off("NlaStrip", "blendmode"), 0); // REPLACE
        write_i16_at(&mut ns, off("NlaStrip", "type"), 0); // NLASTRIP_TYPE_CLIP
        write_large_bhead8(out, "DATA", idx("NlaStrip"), s_ptr, &ns, 1);
    }
}

/// Emit a standalone `bNodeTree` (`ShaderNodeTree`) embedded under a `Material` (`Material.nodetree`)
/// containing `ShaderNodeBsdfPrincipled` linked to `ShaderNodeOutputMaterial`.
pub(super) fn emit_material_shader_tree(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    nt_ptr: u64,
    mat_ptr: u64,
    mat: &BlendMaterialSpec<'_>,
    alloc: &mut impl FnMut() -> u64,
) {
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let n_bsdf = alloc();
    let n_out = alloc();
    let s_bsdf_out = alloc();
    let s_bsdf_base = alloc();
    let s_bsdf_met = alloc();
    let s_bsdf_rough = alloc();
    let s_out_surf = alloc();
    let link_ptr = alloc();
    let dv_base = alloc();
    let dv_met = alloc();
    let dv_rough = alloc();

    let mut nt = blank("bNodeTree");
    write_id_name(&mut nt, off("ID", "name"), "NT", "Shader Nodetree");
    write_i32_at(&mut nt, off("ID", "us"), 1);
    write_i16_at(&mut nt, off("ID", "flag"), 1 << 10); // ID_FLAG_EMBEDDED_DATA
    write_u64_at(&mut nt, off("bNodeTree", "owner_id"), mat_ptr);
    put_cstr(&mut nt, off("bNodeTree", "idname"), 64, "ShaderNodeTree");
    write_i32_at(&mut nt, off("bNodeTree", "type"), 0); // NTREE_SHADER
    write_i32_at(&mut nt, off("bNodeTree", "cur_index"), 3);
    write_u64_at(&mut nt, off("bNodeTree", "nodes"), n_bsdf);
    write_u64_at(&mut nt, off("bNodeTree", "nodes") + 8, n_out);
    write_u64_at(&mut nt, off("bNodeTree", "links"), link_ptr);
    write_u64_at(&mut nt, off("bNodeTree", "links") + 8, link_ptr);
    write_large_bhead8(out, "DATA", idx("bNodeTree"), nt_ptr, &nt, 1);

    let emit_sock = |out: &mut Vec<u8>, ptr: u64, prev: u64, next: u64, ident: &str, name: &str, ty: i16, in_out: i16, sock_id: &str, dv: u64, lk: u64| {
        let mut s = blank("bNodeSocket");
        write_u64_at(&mut s, off("bNodeSocket", "prev"), prev);
        write_u64_at(&mut s, off("bNodeSocket", "next"), next);
        put_cstr(&mut s, off("bNodeSocket", "identifier"), 64, ident);
        put_cstr(&mut s, off("bNodeSocket", "name"), 64, name);
        write_i16_at(&mut s, off("bNodeSocket", "type"), ty);
        write_i16_at(&mut s, off("bNodeSocket", "in_out"), in_out);
        write_i16_at(&mut s, off("bNodeSocket", "limit"), if in_out == 1 { 1 } else { 4095 });
        put_cstr(&mut s, off("bNodeSocket", "idname"), 64, sock_id);
        write_u64_at(&mut s, off("bNodeSocket", "default_value"), dv);
        write_u64_at(&mut s, off("bNodeSocket", "link"), lk);
        write_large_bhead8(out, "DATA", idx("bNodeSocket"), ptr, &s, 1);
    };

    // Principled BSDF
    let mut b = blank("bNode");
    write_u64_at(&mut b, off("bNode", "next"), n_out);
    write_u64_at(&mut b, off("bNode", "inputs"), s_bsdf_base);
    write_u64_at(&mut b, off("bNode", "inputs") + 8, s_bsdf_rough);
    write_u64_at(&mut b, off("bNode", "outputs"), s_bsdf_out);
    write_u64_at(&mut b, off("bNode", "outputs") + 8, s_bsdf_out);
    put_cstr(&mut b, off("bNode", "name"), 64, "Principled BSDF");
    write_i32_at(&mut b, off("bNode", "identifier"), 1);
    put_cstr(&mut b, off("bNode", "idname"), 64, "ShaderNodeBsdfPrincipled");
    write_i16_at(&mut b, off("bNode", "type"), 193); // SH_NODE_BSDF_PRINCIPLED
    write_f32_at(&mut b, off("bNode", "width"), 240.0);
    write_f32_at(&mut b, off("bNode", "height"), 100.0);
    write_large_bhead8(out, "DATA", idx("bNode"), n_bsdf, &b, 1);

    emit_sock(out, s_bsdf_base, 0, s_bsdf_met, "Base Color", "Base Color", 2, 1, "NodeSocketColor", dv_base, 0);
    let mut rgba = blank("bNodeSocketValueRGBA");
    for k in 0..4 { write_f32_at(&mut rgba, off("bNodeSocketValueRGBA", "value") + k * 4, mat.base_color[k]); }
    write_large_bhead8(out, "DATA", idx("bNodeSocketValueRGBA"), dv_base, &rgba, 1);

    emit_sock(out, s_bsdf_met, s_bsdf_base, s_bsdf_rough, "Metallic", "Metallic", 0, 1, "NodeSocketFloatFactor", dv_met, 0);
    let mut f_met = blank("bNodeSocketValueFloat");
    write_f32_at(&mut f_met, off("bNodeSocketValueFloat", "value"), mat.metallic);
    write_f32_at(&mut f_met, off("bNodeSocketValueFloat", "max"), 1.0);
    write_large_bhead8(out, "DATA", idx("bNodeSocketValueFloat"), dv_met, &f_met, 1);

    emit_sock(out, s_bsdf_rough, s_bsdf_met, 0, "Roughness", "Roughness", 0, 1, "NodeSocketFloatFactor", dv_rough, 0);
    let mut f_rgh = blank("bNodeSocketValueFloat");
    write_f32_at(&mut f_rgh, off("bNodeSocketValueFloat", "value"), mat.roughness);
    write_f32_at(&mut f_rgh, off("bNodeSocketValueFloat", "max"), 1.0);
    write_large_bhead8(out, "DATA", idx("bNodeSocketValueFloat"), dv_rough, &f_rgh, 1);

    emit_sock(out, s_bsdf_out, 0, 0, "BSDF", "BSDF", 3, 2, "NodeSocketShader", 0, 0);

    // Output Material
    let mut o = blank("bNode");
    write_u64_at(&mut o, off("bNode", "prev"), n_bsdf);
    write_u64_at(&mut o, off("bNode", "inputs"), s_out_surf);
    write_u64_at(&mut o, off("bNode", "inputs") + 8, s_out_surf);
    put_cstr(&mut o, off("bNode", "name"), 64, "Material Output");
    write_i32_at(&mut o, off("bNode", "identifier"), 2);
    put_cstr(&mut o, off("bNode", "idname"), 64, "ShaderNodeOutputMaterial");
    write_i16_at(&mut o, off("bNode", "type"), 124); // SH_NODE_OUTPUT_MATERIAL
    write_f32_at(&mut o, off("bNode", "width"), 140.0);
    write_f32_at(&mut o, off("bNode", "height"), 100.0);
    write_large_bhead8(out, "DATA", idx("bNode"), n_out, &o, 1);

    emit_sock(out, s_out_surf, 0, 0, "Surface", "Surface", 3, 1, "NodeSocketShader", 0, link_ptr);

    let mut lk = blank("bNodeLink");
    write_u64_at(&mut lk, off("bNodeLink", "fromnode"), n_bsdf);
    write_u64_at(&mut lk, off("bNodeLink", "tonode"), n_out);
    write_u64_at(&mut lk, off("bNodeLink", "fromsock"), s_bsdf_out);
    write_u64_at(&mut lk, off("bNodeLink", "tosock"), s_out_surf);
    write_i32_at(&mut lk, off("bNodeLink", "flag"), 1); // NODE_LINK_VALID
    write_large_bhead8(out, "DATA", idx("bNodeLink"), link_ptr, &lk, 1);
}

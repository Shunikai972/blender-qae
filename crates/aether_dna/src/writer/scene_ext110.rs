//! Wave 110 standalone template-free Blender 5.2.2 LTS `.blend` extensions:
//! - **`FCurve` + `ChannelDriver` + `DriverVar` + `DriverTarget`** attached to `AnimData.drivers`
//!   (`DRIVER_TYPE_SUM = 2` or `DRIVER_TYPE_PYTHON = 1` simple expressions via `expr_simple`,
//!   `DVAR_TYPE_TRANSFORM_CHAN = 3`).
//! - **`bNodeTree`** (`NTREE_GEOMETRY = 3`, `GeometryNodeTree`) with `bNodeTreeInterface`
//!   (`Socket_0` Geometry INPUT, `Socket_1` Geometry OUTPUT), `NodeGroupInput` →
//!   `GeometryNodeTransform` (`Translation`, `Scale`) → `NodeGroupOutput`, attached to a live
//!   `NodesModifierData` (`eModifierType_Nodes = 57`).

use super::*;
use crate::SdnaSchema;

#[derive(Debug, Clone)]
pub struct BlendDriverSpec<'a> {
    pub target_object: &'a str,
    pub rna_path: &'a str,
    pub array_index: i32,
    pub source_object: &'a str,
    pub trans_chan: i16,
    /// `1` = `DRIVER_TYPE_PYTHON` (simple expression), `2` = `DRIVER_TYPE_SUM`, `3` = `MIN`, `4` = `MAX`, `0` = `AVERAGE`.
    pub driver_type: i32,
    pub expression: &'a str,
}

#[derive(Debug, Clone)]
pub struct BlendGeoNodeTreeSpec<'a> {
    pub name: &'a str,
    pub target_object: &'a str,
    pub modifier_name: &'a str,
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct BlendGreasePencilSpec<'a> {
    pub name: &'a str,
    pub layer_name: &'a str,
    pub frame: i32,
    pub points: &'a [[f32; 3]],
    pub radii: &'a [f32],
    pub transform: Transform,
    pub parent: Option<&'a str>,
    pub collection: Option<&'a str>,
}

fn put_cstr(buf: &mut [u8], off: usize, cap: usize, s: &str) {
    let sl = &mut buf[off..off + cap];
    sl.fill(0);
    let n = s.len().min(cap.saturating_sub(1));
    sl[..n].copy_from_slice(&s.as_bytes()[..n]);
}

fn emit_cstr_block(out: &mut Vec<u8>, s: &str, alloc: &mut impl FnMut() -> u64) -> u64 {
    let ptr = alloc();
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    write_large_bhead8(out, "DATA", 0, ptr, &b, 1);
    ptr
}

/// Emit doubly-linked `FCurve` + `ChannelDriver` + `DriverVar` blocks attached to `AnimData.drivers`.
/// Returns `(head_ptr, tail_ptr)`.
pub(super) fn emit_driver_blocks(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    items: &[(&BlendDriverSpec<'_>, u64)],
    alloc: &mut impl FnMut() -> u64,
) -> (u64, u64) {
    if items.is_empty() {
        return (0, 0);
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let fc_ptrs: Vec<u64> = items.iter().map(|_| alloc()).collect();
    for (i, (sp, src_ob_ptr)) in items.iter().enumerate() {
        let drv_ptr = alloc();
        let var_ptr = alloc();
        let bezt_ptr = alloc();
        let rna_ptr = emit_cstr_block(out, sp.rna_path, alloc);

        let mut fc = blank("FCurve");
        if i > 0 { write_u64_at(&mut fc, off("FCurve", "prev"), fc_ptrs[i - 1]); }
        if let Some(&nx) = fc_ptrs.get(i + 1) { write_u64_at(&mut fc, off("FCurve", "next"), nx); }
        write_u64_at(&mut fc, off("FCurve", "driver"), drv_ptr);
        write_u64_at(&mut fc, off("FCurve", "bezt"), bezt_ptr);
        write_i32_at(&mut fc, off("FCurve", "totvert"), 2);
        write_i32_at(&mut fc, off("FCurve", "active_keyframe_index"), 1);
        write_i16_at(&mut fc, off("FCurve", "flag"), 3); // FCURVE_VISIBLE | FCURVE_SELECTED
        write_i16_at(&mut fc, off("FCurve", "extend"), 1); // FCURVE_EXTRAPOLATE_LINEAR
        fc[off("FCurve", "auto_smoothing")] = 1;
        write_i32_at(&mut fc, off("FCurve", "array_index"), sp.array_index);
        write_u64_at(&mut fc, off("FCurve", "rna_path"), rna_ptr);
        write_large_bhead8(out, "DATA", idx("FCurve"), fc_ptrs[i], &fc, 1);

        // Identity linear mapping BezTriple[2]: (0,0) -> (1,1) so FCurve evaluates cleanly.
        let bsz = schema.structs[idx("BezTriple") as usize].size;
        let mut bezt = vec![0u8; bsz * 2];
        let vec_off = off("BezTriple", "vec");
        let ipo_off = off("BezTriple", "ipo");
        for (ki, pt) in [(0.0f32, 0.0f32), (1.0f32, 1.0f32)].iter().enumerate() {
            let base = ki * bsz;
            for h in 0..3 {
                write_f32_at(&mut bezt, base + vec_off + h * 12, pt.0 + (h as f32 - 1.0) * 0.2);
                write_f32_at(&mut bezt, base + vec_off + h * 12 + 4, pt.1);
            }
            bezt[base + ipo_off] = 1; // BEZT_IPO_LIN
        }
        write_large_bhead8(out, "DATA", idx("BezTriple"), bezt_ptr, &bezt, 2);

        let mut drv = blank("ChannelDriver");
        write_u64_at(&mut drv, off("ChannelDriver", "variables"), var_ptr);
        write_u64_at(&mut drv, off("ChannelDriver", "variables") + 8, var_ptr);
        let expr = if sp.expression.is_empty() { "0.0" } else { sp.expression };
        put_cstr(&mut drv, off("ChannelDriver", "expression"), 256, expr);
        write_f32_at(&mut drv, off("ChannelDriver", "influence"), 1.0);
        write_i32_at(&mut drv, off("ChannelDriver", "type"), sp.driver_type);
        write_i32_at(&mut drv, off("ChannelDriver", "flag"), 1 << 4); // DRIVER_FLAG_RENAMEVAR
        write_large_bhead8(out, "DATA", idx("ChannelDriver"), drv_ptr, &drv, 1);

        let mut dv = blank("DriverVar");
        put_cstr(&mut dv, off("DriverVar", "name"), 64, "var");
        dv[off("DriverVar", "num_targets")] = 1;
        dv[off("DriverVar", "type")] = 3; // DVAR_TYPE_TRANSFORM_CHAN
        let t0 = off("DriverVar", "targets");
        write_u64_at(&mut dv, t0 + off("DriverTarget", "id"), *src_ob_ptr);
        write_i16_at(&mut dv, t0 + off("DriverTarget", "transChan"), sp.trans_chan);
        write_i16_at(&mut dv, t0 + off("DriverTarget", "flag"), 3); // DTAR_FLAG_STRUCT_REF | DTAR_FLAG_ID_OB_ONLY
        write_i32_at(&mut dv, t0 + off("DriverTarget", "idtype"), 0x424F); // ID_OB
        write_large_bhead8(out, "DATA", idx("DriverVar"), var_ptr, &dv, 1);
    }
    (fc_ptrs[0], *fc_ptrs.last().unwrap())
}

/// Build a `NodesModifierData` (`eModifierType_Nodes = 57`) block pointing at `nt_ptr`.
pub(super) fn build_nodes_modifier_block(
    schema: &SdnaSchema,
    name: &str,
    nt_ptr: u64,
    prev_ptr: u64,
    persistent_uid: i32,
    alloc: &mut impl FnMut() -> u64,
) -> (i32, u64, Vec<u8>) {
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let ptr = alloc();
    let mut b = vec![0u8; schema.structs[idx("NodesModifierData") as usize].size];
    write_u64_at(&mut b, off("ModifierData", "prev"), prev_ptr);
    write_i32_at(&mut b, off("ModifierData", "type"), 57); // eModifierType_Nodes
    write_i32_at(&mut b, off("ModifierData", "mode"), 3);  // realtime + render
    write_i32_at(&mut b, off("ModifierData", "persistent_uid"), persistent_uid);
    put_cstr(&mut b, off("ModifierData", "name"), 64, name);
    write_u64_at(&mut b, off("NodesModifierData", "node_group"), nt_ptr);
    (idx("NodesModifierData"), ptr, b)
}

/// Emit a standalone `"NT"` `bNodeTree` (`GeometryNodeTree`, `NTREE_GEOMETRY = 3`) containing
/// `NodeGroupInput` → `GeometryNodeTransform` (`Translation`, `Scale`) → `NodeGroupOutput`.
pub(super) fn emit_geometry_node_tree(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    spec: &BlendGeoNodeTreeSpec<'_>,
    nt_ptr: u64,
    alloc: &mut impl FnMut() -> u64,
) -> Result<(), AetherError> {
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let n_in = alloc();
    let n_xf = alloc();
    let n_out = alloc();
    let s_in_geo = alloc();
    let s_xf_geo_in = alloc();
    let s_xf_tr = alloc();
    let s_xf_sc = alloc();
    let s_xf_geo_out = alloc();
    let s_out_geo = alloc();
    let dv_tr = alloc();
    let dv_sc = alloc();
    let lk1 = alloc();
    let lk2 = alloc();
    let iface_in = alloc();
    let iface_out = alloc();
    let iface_arr = alloc();

    let mut nt = blank("bNodeTree");
    IdNameField::from_schema(schema).write(&mut nt, b"NT", spec.name)?;
    write_i32_at(&mut nt, off("ID", "us"), 1);
    put_cstr(&mut nt, off("bNodeTree", "idname"), 64, "GeometryNodeTree");
    write_i32_at(&mut nt, off("bNodeTree", "type"), 3); // NTREE_GEOMETRY
    write_i32_at(&mut nt, off("bNodeTree", "cur_index"), 4);
    write_u64_at(&mut nt, off("bNodeTree", "nodes"), n_in);
    write_u64_at(&mut nt, off("bNodeTree", "nodes") + 8, n_out);
    write_u64_at(&mut nt, off("bNodeTree", "links"), lk1);
    write_u64_at(&mut nt, off("bNodeTree", "links") + 8, lk2);
    // Interface root_panel
    let iface_off = off("bNodeTree", "tree_interface");
    let rp_off = iface_off + off("bNodeTreeInterface", "root_panel");
    write_u64_at(&mut nt, rp_off + off("bNodeTreeInterfacePanel", "items_array"), iface_arr);
    write_i32_at(&mut nt, rp_off + off("bNodeTreeInterfacePanel", "items_num"), 2);
    write_i32_at(&mut nt, iface_off + off("bNodeTreeInterface", "next_uid"), 2);
    write_large_bhead8(out, "NT", idx("bNodeTree"), nt_ptr, &nt, 1);

    // Emit NodeTreeInterface strings AFTER the NT ID block so they live inside NT's DATA map!
    // Blender frees each interface string independently, so empty strings still need distinct allocations.
    let s_desc_in = emit_cstr_block(out, "", alloc);
    let s_default_attr_in = emit_cstr_block(out, "", alloc);
    let s_geo_name_in = emit_cstr_block(out, "Geometry", alloc);
    let s_geo_type_in = emit_cstr_block(out, "NodeSocketGeometry", alloc);
    let s_geo_id_in = emit_cstr_block(out, "Socket_0", alloc);
    let s_desc_out = emit_cstr_block(out, "", alloc);
    let s_default_attr_out = emit_cstr_block(out, "", alloc);
    let s_geo_name_out = emit_cstr_block(out, "Geometry", alloc);
    let s_geo_type_out = emit_cstr_block(out, "NodeSocketGeometry", alloc);
    let s_geo_id_out = emit_cstr_block(out, "Socket_1", alloc);

    // Emit interface items array + sockets
    let mut arr_bytes = Vec::with_capacity(16);
    arr_bytes.extend_from_slice(&iface_in.to_le_bytes());
    arr_bytes.extend_from_slice(&iface_out.to_le_bytes());
    write_large_bhead8(out, "DATA", 0, iface_arr, &arr_bytes, 1);

    for (ptr, nm, desc, default_attr, st, idp, flag) in [
        (iface_in, s_geo_name_in, s_desc_in, s_default_attr_in, s_geo_type_in, s_geo_id_in, 1i32), // INPUT
        (iface_out, s_geo_name_out, s_desc_out, s_default_attr_out, s_geo_type_out, s_geo_id_out, 2i32), // OUTPUT
    ] {
        let mut isock = blank("bNodeTreeInterfaceSocket");
        isock[off("bNodeTreeInterfaceItem", "item_type")] = 1; // NodeTreeInterfaceItemType::Socket
        write_u64_at(&mut isock, off("bNodeTreeInterfaceSocket", "name"), nm);
        write_u64_at(&mut isock, off("bNodeTreeInterfaceSocket", "description"), desc);
        write_u64_at(&mut isock, off("bNodeTreeInterfaceSocket", "default_attribute_name"), default_attr);
        write_u64_at(&mut isock, off("bNodeTreeInterfaceSocket", "socket_type"), st);
        write_u64_at(&mut isock, off("bNodeTreeInterfaceSocket", "identifier"), idp);
        write_i32_at(&mut isock, off("bNodeTreeInterfaceSocket", "flag"), flag);
        write_large_bhead8(out, "DATA", idx("bNodeTreeInterfaceSocket"), ptr, &isock, 1);
    }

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

    // NodeGroupInput
    let mut gi = blank("bNode");
    write_u64_at(&mut gi, off("bNode", "next"), n_xf);
    write_u64_at(&mut gi, off("bNode", "outputs"), s_in_geo);
    write_u64_at(&mut gi, off("bNode", "outputs") + 8, s_in_geo);
    put_cstr(&mut gi, off("bNode", "name"), 64, "Group Input");
    write_i32_at(&mut gi, off("bNode", "identifier"), 1);
    put_cstr(&mut gi, off("bNode", "idname"), 64, "NodeGroupInput");
    write_i16_at(&mut gi, off("bNode", "type"), 7); // NODE_GROUP_INPUT
    write_f32_at(&mut gi, off("bNode", "width"), 140.0);
    write_f32_at(&mut gi, off("bNode", "height"), 100.0);
    write_large_bhead8(out, "DATA", idx("bNode"), n_in, &gi, 1);
    emit_sock(out, s_in_geo, 0, 0, "Socket_0", "Geometry", 10, 2, "NodeSocketGeometry", 0, 0);

    // GeometryNodeTransform
    let mut xf = blank("bNode");
    write_u64_at(&mut xf, off("bNode", "prev"), n_in);
    write_u64_at(&mut xf, off("bNode", "next"), n_out);
    write_u64_at(&mut xf, off("bNode", "inputs"), s_xf_geo_in);
    write_u64_at(&mut xf, off("bNode", "inputs") + 8, s_xf_sc);
    write_u64_at(&mut xf, off("bNode", "outputs"), s_xf_geo_out);
    write_u64_at(&mut xf, off("bNode", "outputs") + 8, s_xf_geo_out);
    put_cstr(&mut xf, off("bNode", "name"), 64, "Transform Geometry");
    write_i32_at(&mut xf, off("bNode", "identifier"), 2);
    put_cstr(&mut xf, off("bNode", "idname"), 64, "GeometryNodeTransform");
    write_i16_at(&mut xf, off("bNode", "type"), 1002); // GEO_NODE_TRANSFORM_GEOMETRY
    write_f32_at(&mut xf, off("bNode", "width"), 140.0);
    write_f32_at(&mut xf, off("bNode", "height"), 100.0);
    write_large_bhead8(out, "DATA", idx("bNode"), n_xf, &xf, 1);

    emit_sock(out, s_xf_geo_in, 0, s_xf_tr, "Geometry", "Geometry", 10, 1, "NodeSocketGeometry", 0, lk1);
    emit_sock(out, s_xf_tr, s_xf_geo_in, s_xf_sc, "Translation", "Translation", 1, 1, "NodeSocketVectorTranslation", dv_tr, 0);
    let mut v_tr = blank("bNodeSocketValueVector");
    for k in 0..3 { write_f32_at(&mut v_tr, off("bNodeSocketValueVector", "value") + k * 4, spec.translation[k]); }
    write_i32_at(&mut v_tr, off("bNodeSocketValueVector", "dimensions"), 3);
    write_f32_at(&mut v_tr, off("bNodeSocketValueVector", "min"), -f32::MAX);
    write_f32_at(&mut v_tr, off("bNodeSocketValueVector", "max"), f32::MAX);
    write_large_bhead8(out, "DATA", idx("bNodeSocketValueVector"), dv_tr, &v_tr, 1);

    emit_sock(out, s_xf_sc, s_xf_tr, 0, "Scale", "Scale", 1, 1, "NodeSocketVectorXYZ", dv_sc, 0);
    let mut v_sc = blank("bNodeSocketValueVector");
    for k in 0..3 { write_f32_at(&mut v_sc, off("bNodeSocketValueVector", "value") + k * 4, spec.scale[k]); }
    write_i32_at(&mut v_sc, off("bNodeSocketValueVector", "dimensions"), 3);
    write_f32_at(&mut v_sc, off("bNodeSocketValueVector", "min"), -f32::MAX);
    write_f32_at(&mut v_sc, off("bNodeSocketValueVector", "max"), f32::MAX);
    write_large_bhead8(out, "DATA", idx("bNodeSocketValueVector"), dv_sc, &v_sc, 1);

    emit_sock(out, s_xf_geo_out, 0, 0, "Geometry", "Geometry", 10, 2, "NodeSocketGeometry", 0, 0);

    // NodeGroupOutput
    let mut go = blank("bNode");
    write_u64_at(&mut go, off("bNode", "prev"), n_xf);
    write_u64_at(&mut go, off("bNode", "inputs"), s_out_geo);
    write_u64_at(&mut go, off("bNode", "inputs") + 8, s_out_geo);
    put_cstr(&mut go, off("bNode", "name"), 64, "Group Output");
    write_i32_at(&mut go, off("bNode", "identifier"), 3);
    put_cstr(&mut go, off("bNode", "idname"), 64, "NodeGroupOutput");
    write_i16_at(&mut go, off("bNode", "type"), 8); // NODE_GROUP_OUTPUT
    write_f32_at(&mut go, off("bNode", "width"), 140.0);
    write_f32_at(&mut go, off("bNode", "height"), 100.0);
    write_large_bhead8(out, "DATA", idx("bNode"), n_out, &go, 1);
    emit_sock(out, s_out_geo, 0, 0, "Socket_1", "Geometry", 10, 1, "NodeSocketGeometry", 0, lk2);

    // Links: GroupInput.Geometry -> Transform.Geometry -> GroupOutput.Geometry
    let mut l1 = blank("bNodeLink");
    write_u64_at(&mut l1, off("bNodeLink", "next"), lk2);
    write_u64_at(&mut l1, off("bNodeLink", "fromnode"), n_in);
    write_u64_at(&mut l1, off("bNodeLink", "tonode"), n_xf);
    write_u64_at(&mut l1, off("bNodeLink", "fromsock"), s_in_geo);
    write_u64_at(&mut l1, off("bNodeLink", "tosock"), s_xf_geo_in);
    write_i32_at(&mut l1, off("bNodeLink", "flag"), 1);
    write_large_bhead8(out, "DATA", idx("bNodeLink"), lk1, &l1, 1);

    let mut l2 = blank("bNodeLink");
    write_u64_at(&mut l2, off("bNodeLink", "prev"), lk1);
    write_u64_at(&mut l2, off("bNodeLink", "fromnode"), n_xf);
    write_u64_at(&mut l2, off("bNodeLink", "tonode"), n_out);
    write_u64_at(&mut l2, off("bNodeLink", "fromsock"), s_xf_geo_out);
    write_u64_at(&mut l2, off("bNodeLink", "tosock"), s_out_geo);
    write_i32_at(&mut l2, off("bNodeLink", "flag"), 1);
    write_large_bhead8(out, "DATA", idx("bNodeLink"), lk2, &l2, 1);
    Ok(())
}

/// Emit a standalone `"GP"` `GreasePencil` v3 ID datablock (`OB_GREASE_PENCIL = 30`) with one
/// `GreasePencilLayer`, one `GreasePencilFrame`, and one `GreasePencilDrawing` (`CurvesGeometry`
/// with `position`, `curve_type = POLY`, and `radius` stored via `AttributeStorage`).
pub(super) fn emit_grease_pencil(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    spec: &BlendGreasePencilSpec<'_>,
    gp_ptr: u64,
    alloc: &mut impl FnMut() -> u64,
) -> Result<(), AetherError> {
    if spec.points.is_empty() || spec.points.len() != spec.radii.len() {
        return Err(AetherError::InvalidInput("GreasePencil points/radii must be non-empty and equal length".into()));
    }
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let off = |ty: &str, n: &str| schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"));
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];

    let n_pts = spec.points.len();
    let d_arr_ptr = alloc();
    let draw_ptr = alloc();
    let attrs_ptr = alloc();
    let grp_ptr = alloc();
    let lay_ptr = alloc();
    let key_ptr = alloc();
    let fr_ptr = alloc();
    let offs_ptr = alloc();

    let mut gp = blank("GreasePencil");
    IdNameField::from_schema(schema).write(&mut gp, b"GP", spec.name)?;
    write_i32_at(&mut gp, off("ID", "us"), 1);
    write_u64_at(&mut gp, off("GreasePencil", "drawing_array"), d_arr_ptr);
    write_i32_at(&mut gp, off("GreasePencil", "drawing_array_size"), 1);
    write_u64_at(&mut gp, off("GreasePencil", "root_group_ptr"), grp_ptr);
    write_u64_at(&mut gp, off("GreasePencil", "active_node"), lay_ptr);
    write_large_bhead8(out, "GP", idx("GreasePencil"), gp_ptr, &gp, 1);

    // drawing_array = [draw_ptr]
    write_large_bhead8(out, "DATA", 0, d_arr_ptr, &draw_ptr.to_le_bytes(), 1);

    // GreasePencilDrawing (`CurvesGeometry`)
    let mut dr = blank("GreasePencilDrawing");
    dr[off("GreasePencilDrawingBase", "type")] = 0; // GP_DRAWING
    let g_off = off("GreasePencilDrawing", "geometry");
    write_u64_at(&mut dr, g_off + off("CurvesGeometry", "curve_offsets"), offs_ptr);
    write_u64_at(&mut dr, g_off + off("CurvesGeometry", "attribute_storage.dna_attributes"), attrs_ptr);
    write_i32_at(&mut dr, g_off + off("CurvesGeometry", "attribute_storage.dna_attributes_num"), 3);
    write_i32_at(&mut dr, g_off + off("CurvesGeometry", "point_size"), n_pts as i32);
    write_i32_at(&mut dr, g_off + off("CurvesGeometry", "curve_size"), 1);
    write_large_bhead8(out, "DATA", idx("GreasePencilDrawing"), draw_ptr, &dr, 1);

    // Build Attribute[3] + AttributeArray payloads (`position`, `curve_type`, `radius`)
    let asz = schema.structs[idx("Attribute") as usize].size;
    let mut attrs_buf = vec![0u8; asz * 3];
    let mut tail_blocks: Vec<(i32, u64, Vec<u8>)> = Vec::new();
    let attr_specs: [(&str, i16, i8, usize, Vec<u8>); 3] = [
        (
            "position", 7, 0, n_pts,
            spec.points.iter().flat_map(|p| p.iter().flat_map(|x| x.to_le_bytes())).collect(),
        ),
        ("curve_type", 1, 4, 1, vec![1u8]), // CURVE_TYPE_POLY = 1
        (
            "radius", 5, 0, n_pts,
            spec.radii.iter().flat_map(|r| r.to_le_bytes()).collect(),
        ),
    ];
    for (ai, (nm, dt, dm, cnt, raw_bytes)) in attr_specs.into_iter().enumerate() {
        let base = ai * asz;
        let nm_p = alloc();
        let mut nb = nm.as_bytes().to_vec(); nb.push(0);
        let aa_p = alloc();
        let raw_p = alloc();
        write_u64_at(&mut attrs_buf, base + off("Attribute", "name"), nm_p);
        write_i16_at(&mut attrs_buf, base + off("Attribute", "data_type"), dt);
        attrs_buf[base + off("Attribute", "domain")] = dm as u8;
        attrs_buf[base + off("Attribute", "storage_type")] = 0; // Array
        write_u64_at(&mut attrs_buf, base + off("Attribute", "data"), aa_p);

        let mut aa = blank("AttributeArray");
        write_u64_at(&mut aa, off("AttributeArray", "data"), raw_p);
        write_u64_at(&mut aa, off("AttributeArray", "size"), cnt as u64);

        tail_blocks.push((0, nm_p, nb));
        tail_blocks.push((idx("AttributeArray"), aa_p, aa));
        tail_blocks.push((0, raw_p, raw_bytes));
    }
    write_large_bhead8(out, "DATA", idx("Attribute"), attrs_ptr, &attrs_buf, 3);
    for (nr, ptr, bytes) in tail_blocks {
        write_large_bhead8(out, "DATA", nr, ptr, &bytes, 1);
    }

    // curve_offsets = [0, n_pts]
    let mut co = Vec::with_capacity(8);
    co.extend_from_slice(&0i32.to_le_bytes());
    co.extend_from_slice(&(n_pts as i32).to_le_bytes());
    write_large_bhead8(out, "DATA", 0, offs_ptr, &co, 1);

    // Root GreasePencilLayerTreeGroup
    let mut grp = blank("GreasePencilLayerTreeGroup");
    grp[off("GreasePencilLayerTreeNode", "type")] = 1; // GP_LAYER_TREE_GROUP
    write_u64_at(&mut grp, off("GreasePencilLayerTreeGroup", "children"), lay_ptr);
    write_u64_at(&mut grp, off("GreasePencilLayerTreeGroup", "children") + 8, lay_ptr);
    write_large_bhead8(out, "DATA", idx("GreasePencilLayerTreeGroup"), grp_ptr, &grp, 1);

    // Single GreasePencilLayer (`base.type = 0`, `flag = 144`, `opacity = 1.0`)
    let lnm_p = alloc();
    let mut lnm_b = spec.layer_name.as_bytes().to_vec(); lnm_b.push(0);
    let mut lay = blank("GreasePencilLayer");
    write_u64_at(&mut lay, off("GreasePencilLayerTreeNode", "parent"), grp_ptr);
    write_u64_at(&mut lay, off("GreasePencilLayerTreeNode", "name"), lnm_p);
    lay[off("GreasePencilLayerTreeNode", "type")] = 0; // GP_LAYER_TREE_LEAF
    write_i32_at(&mut lay, off("GreasePencilLayerTreeNode", "flag"), 144);
    let fs_off = off("GreasePencilLayer", "frames_storage");
    write_u64_at(&mut lay, fs_off + off("GreasePencilLayerFramesMapStorage", "keys"), key_ptr);
    write_u64_at(&mut lay, fs_off + off("GreasePencilLayerFramesMapStorage", "values"), fr_ptr);
    write_i32_at(&mut lay, fs_off + off("GreasePencilLayerFramesMapStorage", "size"), 1);
    write_f32_at(&mut lay, off("GreasePencilLayer", "opacity"), 1.0);
    write_f32x3_at(&mut lay, off("GreasePencilLayer", "scale"), [1.0; 3]);
    for k in 0..4 { write_f32_at(&mut lay, off("GreasePencilLayer", "parentinv") + k * 20, 1.0); }
    write_large_bhead8(out, "DATA", idx("GreasePencilLayer"), lay_ptr, &lay, 1);
    write_large_bhead8(out, "DATA", 0, lnm_p, &lnm_b, 1);
    write_large_bhead8(out, "DATA", 0, key_ptr, &spec.frame.to_le_bytes(), 1);

    let mut fr = blank("GreasePencilFrame");
    write_i32_at(&mut fr, off("GreasePencilFrame", "drawing_index"), 0);
    write_i32_at(&mut fr, off("GreasePencilFrame", "flag"), 2);
    write_large_bhead8(out, "DATA", idx("GreasePencilFrame"), fr_ptr, &fr, 1);
    Ok(())
}

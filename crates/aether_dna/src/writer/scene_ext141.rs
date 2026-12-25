//! Wave 141 standalone template-free Blender 5.2.2 LTS `.blend` writer for `World` (`WO`),
//! legacy `Curve` (`OB_CURVES_LEGACY = 2`, `CU` + `Nurb` `CU_POLY` + `BPoint[]`), and
//! `MetaBall` (`OB_MBALL = 5`, `MB` + `MetaElem[]` `MB_BALL`). Supports raw & Zstd output.

use super::*;
use crate::SdnaSchema;

const DNA: &[u8] = include_bytes!("../blender522.sdna");

#[derive(Debug, Clone)]
pub struct BlendWorldSpec<'a> {
    pub name: &'a str,
    pub horizon_rgb: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct BlendCurveSpec<'a> {
    pub name: &'a str,
    pub points: &'a [[f32; 3]],
    pub radii: &'a [f32],
    pub cyclic: bool,
    pub location: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct BlendMetaElemSpec {
    pub position: [f32; 3],
    pub radius: f32,
    pub stiffness: f32,
}

#[derive(Debug, Clone)]
pub struct BlendMetaBallSpec<'a> {
    pub name: &'a str,
    pub threshold: f32,
    pub elems: &'a [BlendMetaElemSpec],
    pub location: [f32; 3],
}

fn emit_collection_object(
    out: &mut Vec<u8>,
    schema: &SdnaSchema,
    idx: &dyn Fn(&str) -> i32,
    blank: &dyn Fn(&str) -> Vec<u8>,
    link_ptr: u64,
    prev: u64,
    next: u64,
    ob: u64,
) {
    let mut co = blank("CollectionObject");
    if prev != 0 { write_u64_at(&mut co, schema.field_path_offset("CollectionObject", "prev").unwrap(), prev); }
    if next != 0 { write_u64_at(&mut co, schema.field_path_offset("CollectionObject", "next").unwrap(), next); }
    write_u64_at(&mut co, schema.field_path_offset("CollectionObject", "ob").unwrap(), ob);
    write_large_bhead8(out, "DATA", idx("CollectionObject"), link_ptr, &co, 1);
}

fn init_ob(
    schema: &SdnaSchema,
    blank: &dyn Fn(&str) -> Vec<u8>,
    name: &str,
    ob_type: i16,
    data_ptr: u64,
    loc: [f32; 3],
) -> Vec<u8> {
    let mut o = blank("Object");
    write_id_name(&mut o, schema.field_path_offset("ID", "name").unwrap(), "OB", name);
    write_i32_at(&mut o, schema.field_path_offset("ID", "us").unwrap(), 1);
    write_u64_at(&mut o, schema.field_path_offset("Object", "data").unwrap(), data_ptr);
    write_i16_at(&mut o, schema.field_path_offset("Object", "type").unwrap(), ob_type);
    write_i16_at(&mut o, schema.field_path_offset("Object", "rotmode").unwrap(), 1);
    let ol = schema.field_path_offset("Object", "loc").unwrap();
    for k in 0..3 { write_f32_at(&mut o, ol + k * 4, loc[k]); }
    let os = schema.field_path_offset("Object", "size").unwrap();
    for k in 0..3 { write_f32_at(&mut o, os + k * 4, 1.0); }
    let ds = schema.field_path_offset("Object", "dscale").unwrap();
    for k in 0..3 { write_f32_at(&mut o, ds + k * 4, 1.0); }
    write_f32_at(&mut o, schema.field_path_offset("Object", "quat").unwrap(), 1.0);
    write_f32_at(&mut o, schema.field_path_offset("Object", "dquat").unwrap(), 1.0);
    o[schema.field_path_offset("Object", "duplicator_visibility_flag").unwrap()] = 3;
    o[schema.field_path_offset("Object", "dt").unwrap()] = 5;
    let oc = schema.field_path_offset("Object", "col").unwrap();
    for i in 0..4 { write_f32_at(&mut o, oc + i * 4, 1.0); }
    o
}

/// Emit a standalone Blender 5.2.2 LTS `.blend` containing `World`, `Curve`, and `MetaBall` datablocks.
pub fn export_ext141_blend(
    world: Option<&BlendWorldSpec<'_>>,
    curves: &[BlendCurveSpec<'_>],
    metaballs: &[BlendMetaBallSpec<'_>],
    compress_zstd: bool,
) -> Result<Vec<u8>, AetherError> {
    let schema = crate::parse_sdna(DNA, 8, true)?;
    let idx = |n: &str| schema.struct_by_name[n] as i32;
    let blank = |n: &str| vec![0u8; schema.structs[idx(n) as usize].size];
    let off = |ty: &str, n: &str| {
        schema.field_path_offset(ty, n).unwrap_or_else(|| panic!("Missing SDNA {ty}.{n}"))
    };

    let mut addr = 0x20000u64;
    let mut alloc = || { addr += 0x10000; addr };

    let scene = alloc();
    let layer = alloc();
    let master = alloc();
    let tools = alloc();
    let world_ptr = world.map(|_| alloc());
    let cu_ptrs: Vec<(u64, u64)> = curves.iter().map(|_| (alloc(), alloc())).collect();
    let mb_ptrs: Vec<(u64, u64)> = metaballs.iter().map(|_| (alloc(), alloc())).collect();

    let mut all_obs: Vec<u64> = Vec::new();
    for &(ob, _) in &cu_ptrs { all_obs.push(ob); }
    for &(ob, _) in &mb_ptrs { all_obs.push(ob); }
    let co_ptrs: Vec<u64> = all_obs.iter().map(|_| alloc()).collect();

    let mut out = b"BLENDER17-01v0502".to_vec();

    // GLOB
    let mut g = blank("FileGlobal");
    g[..4].copy_from_slice(b"  45");
    for (f, v) in [("subversion", 45), ("minversion", 405), ("minsubversion", 85)] {
        write_i16_at(&mut g, off("FileGlobal", f), v);
    }
    write_u64_at(&mut g, off("FileGlobal", "curscene"), scene);
    write_u64_at(&mut g, off("FileGlobal", "cur_view_layer"), layer);
    write_large_bhead8(&mut out, "GLOB", idx("FileGlobal"), alloc(), &g, 1);

    // Scene
    let mut sc = blank("Scene");
    write_id_name(&mut sc, off("ID", "name"), "SC", "Scene");
    write_i32_at(&mut sc, off("ID", "us"), 1);
    write_u64_at(&mut sc, off("Scene", "master_collection"), master);
    write_u64_at(&mut sc, off("Scene", "toolsettings"), tools);
    if let Some(wp) = world_ptr {
        write_u64_at(&mut sc, off("Scene", "world"), wp);
    }
    for o in [0, 8] { write_u64_at(&mut sc, off("Scene", "view_layers") + o, layer); }
    for (k, v) in [("r.cfra", 1), ("r.sfra", 1), ("r.efra", 250), ("r.xsch", 640), ("r.ysch", 480), ("r.frame_step", 1)] {
        if let Some(o) = schema.field_path_offset("Scene", k) { write_i32_at(&mut sc, o, v); }
    }
    for (k, v) in [("r.frs_sec", 24i16), ("r.size", 100), ("r.framapto", 100), ("r.images", 100)] {
        write_i16_at(&mut sc, off("Scene", k), v);
    }
    for k in ["r.xasp", "r.yasp", "r.frs_sec_base", "r.framelen", "unit.scale_length"] {
        write_f32_at(&mut sc, off("Scene", k), 1.0);
    }
    write_large_bhead8(&mut out, "SC", idx("Scene"), scene, &sc, 1);
    write_large_bhead8(&mut out, "DATA", idx("ToolSettings"), tools, &blank("ToolSettings"), 1);

    // ViewLayer
    let mut vl = blank("ViewLayer");
    let vn = off("ViewLayer", "name");
    vl[vn..vn + 9].copy_from_slice(b"ViewLayer");
    vl[off("ViewLayer", "flag")] = 1;
    write_large_bhead8(&mut out, "DATA", idx("ViewLayer"), layer, &vl, 1);

    // Master Collection
    let mut col = blank("Collection");
    write_id_name(&mut col, off("ID", "name"), "GR", "Scene Collection");
    write_i32_at(&mut col, off("ID", "us"), 1);
    write_i16_at(&mut col, off("ID", "flag"), 1 << 10);
    col[off("Collection", "flag")] = 1 << 5;
    write_u64_at(&mut col, off("Collection", "owner_id"), scene);
    if !co_ptrs.is_empty() {
        write_u64_at(&mut col, off("Collection", "gobject"), co_ptrs[0]);
        write_u64_at(&mut col, off("Collection", "gobject") + 8, *co_ptrs.last().unwrap());
    }
    write_large_bhead8(&mut out, "DATA", idx("Collection"), master, &col, 1);
    for (i, (&link, &ob)) in co_ptrs.iter().zip(&all_obs).enumerate() {
        let prev = if i > 0 { co_ptrs[i - 1] } else { 0 };
        let next = co_ptrs.get(i + 1).copied().unwrap_or(0);
        emit_collection_object(&mut out, &schema, &idx, &blank, link, prev, next, ob);
    }

    // World (`WO`)
    if let (Some(wspec), Some(wp)) = (world, world_ptr) {
        let mut wb = blank("World");
        write_id_name(&mut wb, off("ID", "name"), "WO", wspec.name);
        write_i32_at(&mut wb, off("ID", "us"), 1);
        write_f32_at(&mut wb, off("World", "horr"), wspec.horizon_rgb[0]);
        write_f32_at(&mut wb, off("World", "horg"), wspec.horizon_rgb[1]);
        write_f32_at(&mut wb, off("World", "horb"), wspec.horizon_rgb[2]);
        write_large_bhead8(&mut out, "WO", idx("World"), wp, &wb, 1);
    }

    // Curve Objects (`OB_CURVES_LEGACY = 2`) & `CU` datablocks
    for (c, &(ob, cu)) in curves.iter().zip(&cu_ptrs) {
        let ob_buf = init_ob(&schema, &blank, c.name, 2, cu, c.location);
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        let nurb_ptr = alloc();
        let bp_ptr = alloc();
        let mut cb = blank("Curve");
        write_id_name(&mut cb, off("ID", "name"), "CU", c.name);
        write_i32_at(&mut cb, off("ID", "us"), 1);
        write_u64_at(&mut cb, off("Curve", "nurb"), nurb_ptr);
        write_u64_at(&mut cb, off("Curve", "nurb") + 8, nurb_ptr);
        write_i16_at(&mut cb, off("Curve", "resolu"), 12);
        write_i16_at(&mut cb, off("Curve", "resolv"), 12);
        write_large_bhead8(&mut out, "CU", idx("Curve"), cu, &cb, 1);

        let mut nu = blank("Nurb");
        write_i16_at(&mut nu, off("Nurb", "type"), 0); // CU_POLY
        write_i32_at(&mut nu, off("Nurb", "pntsu"), c.points.len() as i32);
        write_i32_at(&mut nu, off("Nurb", "pntsv"), 1);
        write_i16_at(&mut nu, off("Nurb", "resolu"), 12);
        write_i16_at(&mut nu, off("Nurb", "orderu"), 2);
        if c.cyclic { write_i16_at(&mut nu, off("Nurb", "flagu"), 1); } // CU_NURB_CYCLIC
        write_u64_at(&mut nu, off("Nurb", "bp"), bp_ptr);
        write_large_bhead8(&mut out, "DATA", idx("Nurb"), nurb_ptr, &nu, 1);

        let bp_sz = schema.structs[idx("BPoint") as usize].size;
        let mut bps = vec![0u8; bp_sz * c.points.len().max(1)];
        let vec_off = off("BPoint", "vec");
        let rad_off = off("BPoint", "radius");
        let wt_off = off("BPoint", "weight");
        for (i, p) in c.points.iter().enumerate() {
            let base = i * bp_sz;
            write_f32_at(&mut bps, base + vec_off, p[0]);
            write_f32_at(&mut bps, base + vec_off + 4, p[1]);
            write_f32_at(&mut bps, base + vec_off + 8, p[2]);
            write_f32_at(&mut bps, base + vec_off + 12, 1.0);
            write_f32_at(&mut bps, base + rad_off, c.radii.get(i).copied().unwrap_or(1.0));
            write_f32_at(&mut bps, base + wt_off, 1.0);
        }
        write_large_bhead8(&mut out, "DATA", idx("BPoint"), bp_ptr, &bps, c.points.len().max(1) as i64);
    }

    // MetaBall Objects (`OB_MBALL = 5`) & `MB` datablocks
    for (m, &(ob, mb)) in metaballs.iter().zip(&mb_ptrs) {
        let ob_buf = init_ob(&schema, &blank, m.name, 5, mb, m.location);
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &ob_buf, 1);
        let el_ptrs: Vec<u64> = m.elems.iter().map(|_| alloc()).collect();
        let mut mb_buf = blank("MetaBall");
        write_id_name(&mut mb_buf, off("ID", "name"), "MB", m.name);
        write_i32_at(&mut mb_buf, off("ID", "us"), 1);
        write_f32_at(&mut mb_buf, off("MetaBall", "thresh"), m.threshold);
        write_f32_at(&mut mb_buf, off("MetaBall", "wiresize"), 0.4);
        write_f32_at(&mut mb_buf, off("MetaBall", "rendersize"), 0.2);
        if !el_ptrs.is_empty() {
            write_u64_at(&mut mb_buf, off("MetaBall", "elems"), el_ptrs[0]);
            write_u64_at(&mut mb_buf, off("MetaBall", "elems") + 8, *el_ptrs.last().unwrap());
        }
        write_large_bhead8(&mut out, "MB", idx("MetaBall"), mb, &mb_buf, 1);
        for (i, (e, &ep)) in m.elems.iter().zip(&el_ptrs).enumerate() {
            let mut eb = blank("MetaElem");
            if i > 0 { write_u64_at(&mut eb, off("MetaElem", "prev"), el_ptrs[i - 1]); }
            if let Some(&nx) = el_ptrs.get(i + 1) { write_u64_at(&mut eb, off("MetaElem", "next"), nx); }
            write_i16_at(&mut eb, off("MetaElem", "type"), 0); // MB_BALL
            write_f32_at(&mut eb, off("MetaElem", "x"), e.position[0]);
            write_f32_at(&mut eb, off("MetaElem", "y"), e.position[1]);
            write_f32_at(&mut eb, off("MetaElem", "z"), e.position[2]);
            write_f32_at(&mut eb, off("MetaElem", "rad"), e.radius);
            write_f32_at(&mut eb, off("MetaElem", "s"), e.stiffness);
            write_f32_at(&mut eb, off("MetaElem", "quat"), 1.0);
            write_large_bhead8(&mut out, "DATA", idx("MetaElem"), ep, &eb, 1);
        }
    }

    // DNA1 + ENDB
    write_large_bhead8(&mut out, "DNA1", 0, alloc(), DNA, 1);
    write_large_bhead8(&mut out, "ENDB", 0, 0, &[], 0);
    Ok(if compress_zstd { wrap_zstd_raw_frame(&out) } else { out })
}

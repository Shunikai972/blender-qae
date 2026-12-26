//! Mesh-only scene writer for Blender 5.2.2, little-endian 64-bit.
//! blender522.sdna is the DNA1 structure dictionary (see examples/schema.rs).
//! All ID records, lists, attributes and pointers are constructed here.
use super::*;
const DNA: &[u8] = include_bytes!("../blender522.sdna");

pub fn export_blend_scene(
    items: &[BlendMeshItem<'_>],
    fps: i16,
    compress: bool,
) -> Result<Vec<u8>, AetherError> {
    let err = || {
        AetherError::InvalidInput(
            "Expected unique object names, finite transforms and valid polygon meshes".into(),
        )
    };
    let mut names = std::collections::BTreeSet::new();
    if fps < 1 || items.is_empty() || items.len() > 65535 {
        return Err(err());
    }
    for item in items {
        let m = item.mesh;
        let tr = &item.transform;
        if item.name.is_empty()
            || item.name.len() > 255
            || item.name.contains('\0')
            || !names.insert(item.name)
            || m.faces.is_empty()
            || m.vertices.len() > i32::MAX as usize
            || m.edges.len() > i32::MAX as usize
            || m.vertices
                .iter()
                .chain([&tr.location, &tr.rotation_euler, &tr.scale])
                .flatten()
                .any(|&v| !(v as f32).is_finite())
            || m.faces.iter().map(|f| f.vertices.len()).sum::<usize>() > i32::MAX as usize
            || m.faces
                .iter()
                .any(|f| f.vertices.len() < 3 || f.vertices.iter().any(|&v| v as usize >= m.vertices.len()))
            || m.edges
                .iter()
                .any(|&[a, b]| a == b || a.max(b) as usize >= m.vertices.len())
        {
            return Err(err());
        }
    }
    let schema = crate::parse_sdna(DNA, 8, true)?;
    let idx = |name: &str| schema.struct_by_name[name] as i32;
    let blank = |name: &str| vec![0u8; schema.structs[idx(name) as usize].size];
    let off = |ty: &str, name: &str| {
        schema
            .field_path_offset(ty, name)
            .unwrap_or_else(|| panic!("Missing pinned SDNA field {ty}.{name}"))
    };
    let id = |buf: &mut [u8], prefix: &str, name: &str| {
        // The pinned 5.2 layout uses name[258]. Retain the shorter writer for legacy templates.
        let field = schema.get_struct("ID").unwrap().field("name").unwrap();
        let slot = &mut buf[field.offset..field.offset + field.size];
        slot[..2].copy_from_slice(prefix.as_bytes());
        slot[2..2 + name.len()].copy_from_slice(name.as_bytes());
        write_i32_at(buf, off("ID", "us"), 1);
    };
    let mut out = b"BLENDER17-01v0502".to_vec();
    let mut addr = 0x10000u64;
    let mut alloc = || {
        addr += 0x10000;
        addr
    };
    let scene = alloc();
    let layer = alloc();
    let master = alloc();
    let tools = alloc();
    let pointers: Vec<_> = items.iter().map(|_| (alloc(), alloc(), alloc())).collect();
    let mut g = blank("FileGlobal");
    g[..4].copy_from_slice(b"  45");
    for (field, val) in [("subversion", 45), ("minversion", 405), ("minsubversion", 85)] {
        write_i16_at(&mut g, off("FileGlobal", field), val);
    }
    write_u64_at(&mut g, off("FileGlobal", "curscene"), scene);
    write_u64_at(&mut g, off("FileGlobal", "cur_view_layer"), layer);
    write_large_bhead8(&mut out, "GLOB", idx("FileGlobal"), alloc(), &g, 1);
    let mut sc = blank("Scene");
    id(&mut sc, "SC", "Scene");
    let field = |k| off("Scene", k);
    write_u64_at(&mut sc, field("master_collection"), master);
    write_u64_at(&mut sc, field("toolsettings"), tools);
    for o in [0, 8] {
        write_u64_at(&mut sc, field("view_layers") + o, layer);
    }
    for (k, v) in [
        ("r.cfra", 1),
        ("r.sfra", 1),
        ("r.efra", 250),
        ("r.xsch", 1920),
        ("r.ysch", 1080),
        ("r.frame_step", 1),
    ] {
        if let Some(o) = schema.field_path_offset("Scene", k) {
            write_i32_at(&mut sc, o, v);
        }
    }
    for (k, v) in [
        ("r.frs_sec", fps),
        ("r.size", 100),
        ("r.framapto", 100),
        ("r.images", 100),
    ] {
        write_i16_at(&mut sc, field(k), v);
    }
    for k in [
        "r.xasp",
        "r.yasp",
        "r.frs_sec_base",
        "r.framelen",
        "unit.scale_length",
    ] {
        write_f32_at(&mut sc, field(k), 1.);
    }
    let engine = b"BLENDER_EEVEE";
    let at = field("r.engine");
    sc[at..at + engine.len()].copy_from_slice(engine);
    write_large_bhead8(&mut out, "SC", idx("Scene"), scene, &sc, 1);
    write_large_bhead8(
        &mut out,
        "DATA",
        idx("ToolSettings"),
        tools,
        &blank("ToolSettings"),
        1,
    );
    let mut vl = blank("ViewLayer");
    let n = off("ViewLayer", "name");
    vl[n..n + 9].copy_from_slice(b"ViewLayer");
    vl[off("ViewLayer", "flag")] = 1;
    write_large_bhead8(&mut out, "DATA", idx("ViewLayer"), layer, &vl, 1);
    let mut col = blank("Collection");
    id(&mut col, "GR", "Scene Collection");
    write_i16_at(&mut col, off("ID", "flag"), 1 << 10);
    col[off("Collection", "flag")] = 1 << 5;
    write_u64_at(&mut col, off("Collection", "owner_id"), scene);
    write_u64_at(&mut col, off("Collection", "gobject"), pointers[0].0);
    write_u64_at(
        &mut col,
        off("Collection", "gobject") + 8,
        pointers.last().unwrap().0,
    );
    write_large_bhead8(&mut out, "DATA", idx("Collection"), master, &col, 1);
    for (i, &(link, ob, _)) in pointers.iter().enumerate() {
        let mut co = blank("CollectionObject");
        if i > 0 {
            write_u64_at(&mut co, off("CollectionObject", "prev"), pointers[i - 1].0);
        }
        if let Some(next) = pointers.get(i + 1) {
            write_u64_at(&mut co, off("CollectionObject", "next"), next.0);
        }
        write_u64_at(&mut co, off("CollectionObject", "ob"), ob);
        write_large_bhead8(&mut out, "DATA", idx("CollectionObject"), link, &co, 1);
    }
    for (item, &(_, ob, me)) in items.iter().zip(&pointers) {
        let t = &item.transform;
        let mut o = blank("Object");
        id(&mut o, "OB", item.name);
        let field = |k| off("Object", k);
        write_u64_at(&mut o, field("data"), me);
        write_i16_at(&mut o, field("type"), 1);
        write_i16_at(&mut o, field("rotmode"), 1);
        o[field("duplicator_visibility_flag")] = 3;
        o[field("dt")] = 5;
        for (k, v) in [
            ("loc", t.location),
            ("rot", t.rotation_euler),
            ("size", t.scale),
            ("dscale", [1.; 3]),
        ] {
            write_f32x3_at(&mut o, field(k), v);
        }
        for k in ["quat", "dquat"] {
            write_f32_at(&mut o, field(k), 1.);
        }
        for i in 0..4 {
            write_f32_at(&mut o, field("col") + 4 * i, 1.);
            for k in ["parentinv", "constinv"] {
                write_f32_at(&mut o, field(k) + 20 * i, 1.);
            }
        }
        write_large_bhead8(&mut out, "OB", idx("Object"), ob, &o, 1);
        let (nv, ne, np, nl, po, attrs, nattrs, blocks) = build_mesh_attr_blocks(
            &schema,
            item.mesh,
            idx("Attribute"),
            idx("AttributeArray"),
            &mut alloc,
        )?;
        let mut m = blank("Mesh");
        id(&mut m, "ME", item.name);
        for (k, v) in [
            ("totvert", nv),
            ("totedge", ne),
            ("totpoly", np),
            ("totloop", nl),
            ("attribute_storage.dna_attributes_num", nattrs),
            ("act_face", -1),
        ] {
            write_i32_at(&mut m, off("Mesh", k), v);
        }
        write_u64_at(&mut m, off("Mesh", "poly_offset_indices"), po);
        write_u64_at(&mut m, off("Mesh", "attribute_storage.dna_attributes"), attrs);
        write_f32x3_at(&mut m, off("Mesh", "size"), [1.; 3]);
        let mut groups = Vec::new();
        codex_deform::write_groups(&schema, item.mesh, &mut m, &mut groups, &mut alloc)?;
        write_large_bhead8(&mut out, "ME", idx("Mesh"), me, &m, 1);
        out.extend(groups);
        for (nr, ptr, count, bytes) in blocks {
            write_large_bhead8(&mut out, "DATA", nr, ptr, &bytes, count);
        }
    }
    write_large_bhead8(&mut out, "DNA1", 0, alloc(), DNA, 1);
    write_large_bhead8(&mut out, "ENDB", 0, 0, &[], 0);
    Ok(if compress { wrap_zstd_raw_frame(&out) } else { out })
}

#![forbid(unsafe_code)]
//! Wave 280 differential runner for `dna.sdna`: live Blender 5.2.2 LTS `DNA1` schema lookup
//! across 8 core structs + 32/64-bit, big-endian, long-ID-name, and schema-evolution tests.
use aether_dna::sdna_compat::{build_legacy_blend, reconstruct_struct};
use aether_dna::{BlendFile, SdnaField, SdnaSchema, SdnaStruct};
use std::collections::BTreeMap;
use std::path::Path;

fn j_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn j_str_vec(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| j_str(s)).collect::<Vec<_>>().join(","))
}

fn make_synthetic_schema(defs: &[(&str, u16, &[(&str, &str, bool, usize)])], ptr_size: usize) -> SdnaSchema {
    let mut names = Vec::<String>::new();
    let mut types = vec![
        "char".to_string(),
        "short".to_string(),
        "int".to_string(),
        "float".to_string(),
        "double".to_string(),
        "void".to_string(),
    ];
    let mut type_lens = vec![1u16, 2, 4, 4, 8, 0];
    let mut struct_by_name = BTreeMap::new();
    let mut structs = Vec::new();

    for &(sname, ssize, _) in defs {
        if !types.iter().any(|t| t == sname) {
            types.push(sname.to_string());
            type_lens.push(ssize);
        }
    }
    for &(sname, ssize, raw_fields) in defs {
        let mut fields = Vec::new();
        let mut off = 0usize;
        for &(ft, rn, is_ptr, mul) in raw_fields {
            if !names.iter().any(|n| n == rn) {
                names.push(rn.to_string());
            }
            let fti = types.iter().position(|t| t == ft).unwrap();
            let esz = if is_ptr { ptr_size } else { type_lens[fti] as usize };
            let sz = esz * mul;
            let field_name = rn
                .split('[')
                .next()
                .unwrap_or(rn)
                .trim_start_matches('*')
                .to_string();
            fields.push(SdnaField {
                type_name: ft.to_string(),
                raw_name: rn.to_string(),
                field_name,
                offset: off,
                size: sz,
                is_pointer: is_ptr,
            });
            off += sz;
        }
        assert_eq!(off, ssize as usize, "schema size mismatch for {sname}");
        struct_by_name.insert(sname.to_string(), structs.len());
        structs.push(SdnaStruct {
            name: sname.to_string(),
            size: ssize as usize,
            fields,
        });
    }
    SdnaSchema { names, types, type_lens, structs, struct_by_name }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let live_blend = Path::new(&args[0]);
    let bf = BlendFile::open(live_blend).unwrap();

    let key_structs = [
        ("FileGlobal", &["filename", "curscene", "subversion"][..]),
        ("Scene", &["id", "camera", "world", "r"][..]),
        ("Object", &["id", "type", "data", "loc", "rot", "size", "modifiers"][..]),
        ("Mesh", &["id", "totvert", "totedge", "totpoly", "totloop", "attribute_storage"][..]),
        ("Material", &["id", "r", "g", "b", "metallic", "roughness"][..]),
        ("bArmature", &["id", "bonebase", "edbo"][..]),
        ("bAction", &["id", "curves", "layer_array"][..]),
        ("ModifierData", &["next", "prev", "type", "mode", "name"][..]),
    ];
    let mut struct_entries = Vec::new();
    for &(sname, fields) in &key_structs {
        let resolved_name = if bf.sdna.get_struct(sname).is_some() {
            sname
        } else if sname == "bArmature" && bf.sdna.get_struct("Armature").is_some() {
            "Armature"
        } else if sname == "bAction" && bf.sdna.get_struct("Action").is_some() {
            "Action"
        } else {
            sname
        };
        if let Some(st) = bf.sdna.get_struct(resolved_name) {
            let mut fentries = Vec::new();
            for &fnm in fields {
                if let Some(f) = st.field(fnm) {
                    fentries.push(format!(
                        "{}:{{\"offset\":{},\"size\":{},\"type\":{},\"is_pointer\":{}}}",
                        j_str(fnm), f.offset, f.size, j_str(&f.type_name), f.is_pointer
                    ));
                }
            }
            struct_entries.push(format!(
                "{}:{{\"resolved\":{},\"size\":{},\"field_count\":{},\"fields\":{{{}}}}}",
                j_str(sname), j_str(resolved_name), st.size, st.fields.len(), fentries.join(",")
            ));
        }
    }

    let id_name_size = bf
        .sdna
        .get_struct("ID")
        .and_then(|s| s.field("name"))
        .map(|f| f.size)
        .unwrap_or(0);
    let long_obj_names: Vec<String> = bf.extract_objects().into_iter().map(|o| o.name).collect();
    let mat_names: Vec<String> = bf.extract_material_details().into_iter().map(|m| m.name).collect();
    let act_names: Vec<String> = bf.extract_named_blocks("AC").into_iter().map(|a| a.name).collect();
    let arm_names: Vec<String> = bf.extract_named_blocks("AR").into_iter().map(|a| a.name).collect();

    // Synthetic 32-bit BE legacy .blend (v279) -> BlendFile parse -> reconstruct_struct into 64-bit LE evolved schema
    let s32 = make_synthetic_schema(
        &[
            ("ID", 66, &[("char", "name[66]", false, 66)]),
            (
                "Object",
                66 + 4 + 2 + 4 + 4 + 12,
                &[
                    ("ID", "id", false, 1),
                    ("int", "removed_flag", false, 1),
                    ("short", "type", false, 1),
                    ("void", "*data", true, 1),
                    ("float", "custom_w", false, 1),
                    ("float", "loc[3]", false, 3),
                ],
            ),
        ],
        4,
    );
    let s64 = make_synthetic_schema(
        &[
            ("ID", 258, &[("char", "name[258]", false, 258)]),
            (
                "Object",
                258 + 12 + 8 + 8 + 4 + 4,
                &[
                    ("ID", "id", false, 1),
                    ("float", "loc[3]", false, 3),
                    ("void", "*data", true, 1),
                    ("double", "custom_w", false, 1),
                    ("int", "type", false, 1),
                    ("int", "added_v5", false, 1),
                ],
            ),
        ],
        8,
    );
    let mut ob32 = vec![0u8; 66 + 4 + 2 + 4 + 4 + 12];
    ob32[..9].copy_from_slice(b"OBLegacy1");
    ob32[66..70].copy_from_slice(&42i32.to_be_bytes());
    ob32[70..72].copy_from_slice(&1i16.to_be_bytes());
    ob32[72..76].copy_from_slice(&0x00A0_B0C0u32.to_be_bytes());
    ob32[76..80].copy_from_slice(&2.25f32.to_be_bytes());
    ob32[80..84].copy_from_slice(&1.5f32.to_be_bytes());
    ob32[84..88].copy_from_slice(&(-2.5f32).to_be_bytes());
    ob32[88..92].copy_from_slice(&3.5f32.to_be_bytes());

    let legacy_be = build_legacy_blend(4, false, 279, &s32, &[("OB", 1, 0x0001_2340, 1, &ob32)]).unwrap();
    let legacy_bf = BlendFile::from_bytes(&legacy_be).unwrap();
    let legacy_objs = legacy_bf.extract_objects();
    let (evolved, rep) = reconstruct_struct(&legacy_bf.sdna, 4, false, "Object", &ob32, &s64, 8, true, "Object").unwrap();
    let ev_name_end = evolved[..258].iter().position(|&b| b == 0).unwrap_or(258);
    let ev_name = std::str::from_utf8(&evolved[..ev_name_end]).unwrap();
    let ev_loc = [
        f32::from_le_bytes(evolved[258..262].try_into().unwrap()),
        f32::from_le_bytes(evolved[262..266].try_into().unwrap()),
        f32::from_le_bytes(evolved[266..270].try_into().unwrap()),
    ];
    let ev_data = u64::from_le_bytes(evolved[270..278].try_into().unwrap());
    let ev_w = f64::from_le_bytes(evolved[278..286].try_into().unwrap());
    let ev_type = i32::from_le_bytes(evolved[286..290].try_into().unwrap());
    let ev_added = i32::from_le_bytes(evolved[290..294].try_into().unwrap());

    let s64_ptr = make_synthetic_schema(&[("P", 8, &[("void", "*ptr", true, 1)])], 8);
    let s32_ptr = make_synthetic_schema(&[("P", 4, &[("void", "*ptr", true, 1)])], 4);
    let ptr_trunc_rejected = reconstruct_struct(
        &s64_ptr,
        8,
        true,
        "P",
        &0x2_0000_0001u64.to_le_bytes(),
        &s32_ptr,
        4,
        true,
        "P",
    )
    .is_err();

    let mut neg_bhead = b"BLENDER_v279TEST".to_vec();
    neg_bhead.extend_from_slice(&(-4i32).to_le_bytes());
    neg_bhead.extend_from_slice(&[0u8; 16]);
    let neg_bhead_rejected = BlendFile::from_bytes(&neg_bhead).is_err();

    println!(
        "{{\"header\":{{\"version\":{},\"format_version\":{},\"pointer_size\":{},\"little_endian\":{},\"compressed\":{},\"sdna_structs\":{},\"id_name_size\":{}}},\"structs\":{{{}}},\"object_names\":{},\"material_names\":{},\"action_names\":{},\"armature_names\":{},\"legacy_32be\":{{\"pointer_size\":{},\"little_endian\":{},\"version\":{},\"parsed_name\":{},\"parsed_data_ptr\":{},\"parsed_loc\":[{},{},{}]}},\"evolved_64le\":{{\"name\":{},\"loc\":[{},{},{}],\"data_ptr\":{},\"custom_w\":{},\"type\":{},\"added_v5\":{},\"report\":{{\"copied_fields\":{},\"widened_fields\":{},\"narrowed_fields\":{},\"zeroed_added_fields\":{},\"dropped_removed_fields\":{},\"converted_pointers\":{}}}}},\"guards\":{{\"ptr_64_to_32_trunc_rejected\":{},\"bad_magic_rejected\":{},\"truncated_header_rejected\":{},\"negative_bhead4_rejected\":{}}}}}",
        bf.header.file_version,
        bf.header.file_format_version,
        bf.header.pointer_size,
        bf.header.little_endian,
        j_str(&bf.header.compressed),
        bf.sdna.structs.len(),
        id_name_size,
        struct_entries.join(","),
        j_str_vec(&long_obj_names),
        j_str_vec(&mat_names),
        j_str_vec(&act_names),
        j_str_vec(&arm_names),
        legacy_bf.header.pointer_size,
        legacy_bf.header.little_endian,
        legacy_bf.header.file_version,
        j_str(&legacy_objs[0].name),
        legacy_objs[0].data_ptr,
        legacy_objs[0].transform.location[0],
        legacy_objs[0].transform.location[1],
        legacy_objs[0].transform.location[2],
        j_str(ev_name),
        ev_loc[0], ev_loc[1], ev_loc[2],
        ev_data,
        ev_w,
        ev_type,
        ev_added,
        rep.copied_fields,
        rep.widened_fields,
        rep.narrowed_fields,
        rep.zeroed_added_fields,
        rep.dropped_removed_fields,
        rep.converted_pointers,
        ptr_trunc_rejected,
        BlendFile::from_bytes(b"NOTABLEND").is_err(),
        BlendFile::from_bytes(b"BLENDER17-").is_err(),
        neg_bhead_rejected
    );
}

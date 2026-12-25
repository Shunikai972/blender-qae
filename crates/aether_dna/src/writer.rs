//! Pure-Rust Blender 5.2.2 LTS `.blend` binary writer (`BLENDER17-01v0502`, `LargeBHead8`).
//!
//! Uses a valid template `.blend` file for `DNA1`/workspace/scene boilerplate, rewrites the target
//! `OB` transform/name and `ME` `AttributeStorage` arrays (`position`, `.edge_verts`,
//! `.corner_vert`, `.corner_edge`, `poly_offset_indices`) with fresh non-colliding `old_ptr` IDs,
//! and emits an uncompressed `.blend` file readable directly by Blender 5.2.2 LTS.

use crate::{BHeadFormat, BlendFile};
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_math::Transform;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn write_large_bhead8(out: &mut Vec<u8>, code: &str, sdna_nr: i32, old_ptr: u64, payload: &[u8], nr: i64) {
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

fn write_u64_at(buf: &mut [u8], off: usize, val: u64) {
    buf[off..off + 8].copy_from_slice(&val.to_le_bytes());
}

fn write_i32_at(buf: &mut [u8], off: usize, val: i32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

fn write_f32_at(buf: &mut [u8], off: usize, val: f32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

fn write_i16_at(buf: &mut [u8], off: usize, val: i16) {
    buf[off..off + 2].copy_from_slice(&val.to_le_bytes());
}

fn write_f32x3_at(buf: &mut [u8], off: usize, v: [f64; 3]) {
    buf[off..off + 4].copy_from_slice(&(v[0] as f32).to_le_bytes());
    buf[off + 4..off + 8].copy_from_slice(&(v[1] as f32).to_le_bytes());
    buf[off + 8..off + 12].copy_from_slice(&(v[2] as f32).to_le_bytes());
}

fn write_id_name(buf: &mut [u8], off: usize, prefix: &str, name: &str) {
    let full = format!("{prefix}{name}");
    let slot = &mut buf[off..off + 66];
    slot.fill(0);
    let n = full.len().min(65);
    slot[..n].copy_from_slice(&full.as_bytes()[..n]);
}

/// Optional metadata overrides applied when emitting a Blender 5.2.2 LTS `.blend` file.
#[derive(Debug, Clone, Default)]
pub struct BlendScenePatch {
    pub camera_lens_mm: Option<f32>,
    pub light_energy: Option<f32>,
    pub light_color: Option<[f32; 3]>,
    pub material_base_color: Option<[f32; 3]>,
    pub material_metallic: Option<f32>,
    pub material_roughness: Option<f32>,
    pub scene_fps: Option<i16>,
    pub scene_frame_start: Option<i32>,
    pub scene_frame_end: Option<i32>,
    pub scene_res: Option<(i32, i32)>,
}

/// Write a valid Blender 5.2.2 LTS `.blend` file containing `object_name` with arbitrary `mesh`,
/// `transform`, and optional camera/light/material/scene metadata patches.
pub fn write_scene_blend_v5(
    template_path: &Path,
    out_path: &Path,
    object_name: &str,
    mesh: &Mesh,
    transform: Transform,
    patch: &BlendScenePatch,
) -> Result<usize, AetherError> {
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let bytes = write_blend_inner(&tpl, object_name, mesh, transform, patch)?;
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(bytes.len())
}

/// Write a valid Blender 5.2.2 LTS `.blend` file containing `object_name` with arbitrary `mesh` and `transform`.
pub fn write_mesh_blend_v5(
    template_path: &Path,
    out_path: &Path,
    object_name: &str,
    mesh: &Mesh,
    transform: Transform,
) -> Result<usize, AetherError> {
    write_scene_blend_v5(template_path, out_path, object_name, mesh, transform, &BlendScenePatch::default())
}

fn write_blend_inner(
    tpl: &BlendFile,
    object_name: &str,
    mesh: &Mesh,
    transform: Transform,
    patch: &BlendScenePatch,
) -> Result<Vec<u8>, AetherError> {

    let me_s = tpl.sdna.get_struct("Mesh").ok_or_else(|| AetherError::ParseError("Missing Mesh struct in SDNA".into()))?;
    let ob_s = tpl.sdna.get_struct("Object").ok_or_else(|| AetherError::ParseError("Missing Object struct in SDNA".into()))?;
    let attr_idx = tpl.sdna.struct_by_name.get("Attribute").copied().unwrap_or(0);
    let attr_s = tpl.sdna.structs.get(attr_idx).ok_or_else(|| AetherError::ParseError("Missing Attribute struct in SDNA".into()))?;
    let arr_idx = tpl.sdna.struct_by_name.get("AttributeArray").copied().unwrap_or(0);
    let arr_s = tpl.sdna.structs.get(arr_idx).ok_or_else(|| AetherError::ParseError("Missing AttributeArray struct in SDNA".into()))?;
    // In Blender DNA1, BHead.SDNAnr is the struct index in `structs`
    let attr_sdna_nr = attr_idx as i32;
    let arr_sdna_nr = arr_idx as i32;

    let off_id_name = tpl.sdna.field_path_offset("ID", "name").unwrap_or(0);
    let off_totvert = me_s.field_offset("totvert").unwrap_or(432);
    let off_totedge = me_s.field_offset("totedge").unwrap_or(436);
    let off_totpoly = me_s.field_offset("totpoly").unwrap_or(440);
    let off_totloop = me_s.field_offset("totloop").unwrap_or(444);
    let off_poly_idx = me_s.field_offset("poly_offset_indices").unwrap_or(448);
    let off_attrs_ptr = tpl.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes").unwrap_or(456);
    let off_attrs_num = tpl.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes_num").unwrap_or(464);

    // Build edge lookup and loop arrays from `mesh`
    let mut edge_map: BTreeMap<[u32; 2], i32> = BTreeMap::new();
    let mut edges: Vec<[i32; 2]> = Vec::with_capacity(mesh.edges.len());
    for &[a, b] in &mesh.edges {
        let key = if a < b { [a, b] } else { [b, a] };
        let ei = edges.len() as i32;
        edge_map.entry(key).or_insert_with(|| {
            edges.push([a as i32, b as i32]);
            ei
        });
    }
    let mut poly_offsets: Vec<i32> = Vec::with_capacity(mesh.faces.len() + 1);
    let mut corner_verts: Vec<i32> = Vec::new();
    let mut corner_edges: Vec<i32> = Vec::new();
    poly_offsets.push(0);
    for f in &mesh.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            let key = if a < b { [a, b] } else { [b, a] };
            let ei = *edge_map.entry(key).or_insert_with(|| {
                let id = edges.len() as i32;
                edges.push([a as i32, b as i32]);
                id
            });
            corner_verts.push(a as i32);
            corner_edges.push(ei);
        }
        poly_offsets.push(corner_verts.len() as i32);
    }

    let pos_bytes: Vec<u8> = mesh.vertices.iter().flat_map(|v| {
        let mut b = [0u8; 12];
        b[0..4].copy_from_slice(&(v[0] as f32).to_le_bytes());
        b[4..8].copy_from_slice(&(v[1] as f32).to_le_bytes());
        b[8..12].copy_from_slice(&(v[2] as f32).to_le_bytes());
        b
    }).collect();
    let edge_bytes: Vec<u8> = edges.iter().flat_map(|e| {
        let mut b = [0u8; 8];
        b[0..4].copy_from_slice(&e[0].to_le_bytes());
        b[4..8].copy_from_slice(&e[1].to_le_bytes());
        b
    }).collect();
    let cv_bytes: Vec<u8> = corner_verts.iter().flat_map(|x| x.to_le_bytes()).collect();
    let ce_bytes: Vec<u8> = corner_edges.iter().flat_map(|x| x.to_le_bytes()).collect();
    let po_bytes: Vec<u8> = poly_offsets.iter().flat_map(|x| x.to_le_bytes()).collect();

    // Fresh non-colliding synthetic heap addresses for our replaced Mesh AttributeStorage blocks
    let mut next_ptr = 0x00F0_A000_0000_1000_u64;
    let mut alloc_ptr = || -> u64 {
        let p = next_ptr;
        next_ptr += 0x100;
        p
    };

    let p_poly_off = alloc_ptr();
    let p_attrs_arr = alloc_ptr();

    // Attribute definitions matching Blender 5.2.2 LTS `AttributeStorage`:
    // (name, data_type, domain, storage_type=0(Array), element_count, payload_bytes)
    let attr_defs: [(&str, i16, i8, i64, &[u8]); 4] = [
        ("position", 7, 0, mesh.vertices.len() as i64, &pos_bytes),
        (".edge_verts", 4, 1, edges.len() as i64, &edge_bytes),
        (".corner_vert", 3, 3, corner_verts.len() as i64, &cv_bytes),
        (".corner_edge", 3, 3, corner_edges.len() as i64, &ce_bytes),
    ];

    let attr_stride = attr_s.size;
    let attr_name_off = attr_s.field_offset("name").unwrap_or(0);
    let attr_dt_off = attr_s.field_offset("data_type").unwrap_or(8);
    let attr_dom_off = attr_s.field_offset("domain").unwrap_or(10);
    let attr_st_off = attr_s.field_offset("storage_type").unwrap_or(11);
    let attr_data_off = attr_s.field_offset("data").unwrap_or(16);

    let arr_size = arr_s.size;
    let arr_data_off = arr_s.field_offset("data").unwrap_or(0);
    let arr_cnt_off = arr_s.field_offset("size").unwrap_or(16);
    let arr_single_off = arr_s.field_offset("is_single").unwrap_or(24);

    let mut attr_struct_buf = vec![0u8; attr_stride * attr_defs.len()];
    let mut extra_blocks: Vec<(i32, u64, i64, Vec<u8>)> = Vec::new();
    extra_blocks.push((0, p_poly_off, 1, po_bytes));

    for (i, &(aname, dtype, dom, count, pay)) in attr_defs.iter().enumerate() {
        let p_name = alloc_ptr();
        let p_arr = alloc_ptr();
        let p_pay = alloc_ptr();

        let mut name_c = aname.as_bytes().to_vec();
        name_c.push(0);
        extra_blocks.push((0, p_name, 1, name_c));

        let mut arr_buf = vec![0u8; arr_size];
        write_u64_at(&mut arr_buf, arr_data_off, p_pay);
        arr_buf[arr_cnt_off..arr_cnt_off + 8].copy_from_slice(&count.to_le_bytes());
        arr_buf[arr_single_off] = 0;
        extra_blocks.push((arr_sdna_nr, p_arr, 1, arr_buf));
        extra_blocks.push((0, p_pay, 1, pay.to_vec()));

        let base = i * attr_stride;
        write_u64_at(&mut attr_struct_buf, base + attr_name_off, p_name);
        attr_struct_buf[base + attr_dt_off..base + attr_dt_off + 2].copy_from_slice(&dtype.to_le_bytes());
        attr_struct_buf[base + attr_dom_off] = dom as u8;
        attr_struct_buf[base + attr_st_off] = 0; // array storage
        write_u64_at(&mut attr_struct_buf, base + attr_data_off, p_arr);
    }
    extra_blocks.push((attr_sdna_nr, p_attrs_arr, attr_defs.len() as i64, attr_struct_buf));

    // Re-emit file with patched OB and ME + appended fresh AttributeStorage DATA blocks right after ME
    let mut out = Vec::with_capacity(tpl.raw.len() + pos_bytes.len() + 4096);
    out.extend_from_slice(b"BLENDER17-01v0502");

    let target_me_ptr = tpl.blocks.iter().find(|b| b.code == "ME").map(|b| b.old_ptr).unwrap_or(0);
    let off_ob_data = ob_s.field_offset("data").unwrap_or(0);
    let mut replaced_me = false;
    let mut replaced_ob = false;
    for b in &tpl.blocks {
        let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if b.code == "ME" && !replaced_me {
            replaced_me = true;
            let mut me_buf = slice.to_vec();
            write_id_name(&mut me_buf, off_id_name, "ME", object_name);
            write_i32_at(&mut me_buf, off_totvert, mesh.vertices.len() as i32);
            write_i32_at(&mut me_buf, off_totedge, edges.len() as i32);
            write_i32_at(&mut me_buf, off_totpoly, mesh.faces.len() as i32);
            write_i32_at(&mut me_buf, off_totloop, corner_verts.len() as i32);
            write_u64_at(&mut me_buf, off_poly_idx, p_poly_off);
            write_u64_at(&mut me_buf, off_attrs_ptr, p_attrs_arr);
            write_i32_at(&mut me_buf, off_attrs_num, attr_defs.len() as i32);
            // Zero legacy CustomData layer pointers/counts so Blender reads exclusively AttributeStorage
            for cd_name in ["vdata", "edata", "pdata", "ldata"] {
                if let Some(off) = me_s.field_offset(cd_name) {
                    if let Some(cd_s) = tpl.sdna.get_struct("CustomData") {
                        if let Some(lo) = cd_s.field_offset("layers") { write_u64_at(&mut me_buf, off + lo, 0); }
                        if let Some(to) = cd_s.field_offset("totlayer") { write_i32_at(&mut me_buf, off + to, 0); }
                        if let Some(mo) = cd_s.field_offset("maxlayer") { write_i32_at(&mut me_buf, off + mo, 0); }
                    }
                }
            }
            write_large_bhead8(&mut out, "ME", b.sdna_nr, b.old_ptr, &me_buf, b.nr);
            for (sdna_nr, ptr, nr, pay) in &extra_blocks {
                write_large_bhead8(&mut out, "DATA", *sdna_nr, *ptr, pay, *nr);
            }
        } else if b.code == "OB" && !replaced_ob && off_ob_data > 0 && slice.len() >= off_ob_data + 8 && u64::from_le_bytes(slice[off_ob_data..off_ob_data + 8].try_into().unwrap()) == target_me_ptr {
            replaced_ob = true;
            let mut ob_buf = slice.to_vec();
            write_id_name(&mut ob_buf, off_id_name, "OB", object_name);
            if let Some(lo) = ob_s.field_offset("loc") { write_f32x3_at(&mut ob_buf, lo, transform.location); }
            if let Some(ro) = ob_s.field_offset("rot") { write_f32x3_at(&mut ob_buf, ro, transform.rotation_euler); }
            if let Some(so) = ob_s.field_offset("scale").or_else(|| ob_s.field_offset("size")) { write_f32x3_at(&mut ob_buf, so, transform.scale); }
            write_large_bhead8(&mut out, "OB", b.sdna_nr, b.old_ptr, &ob_buf, b.nr);
        } else if b.code == "CA" && patch.camera_lens_mm.is_some() {
            let mut buf = slice.to_vec();
            if let Some(cs) = tpl.sdna.get_struct("Camera") {
                if let (Some(lo), Some(lens)) = (cs.field_offset("lens"), patch.camera_lens_mm) {
                    write_f32_at(&mut buf, lo, lens);
                }
            }
            write_large_bhead8(&mut out, "CA", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "LA" && (patch.light_energy.is_some() || patch.light_color.is_some()) {
            let mut buf = slice.to_vec();
            if let Some(ls) = tpl.sdna.get_struct("Light").or_else(|| tpl.sdna.get_struct("Lamp")) {
                // Blender 5.x `dna_rename_defs.h`: `Lamp.energy_new` -> `Light.energy` (`Lamp.energy` is deprecated!)
                if let (Some(o), Some(e)) = (ls.field_offset("energy_new").or_else(|| ls.field_offset("energy")), patch.light_energy) { write_f32_at(&mut buf, o, e); }
                if let Some(c) = patch.light_color {
                    if let Some(o) = ls.field_offset("r") { write_f32_at(&mut buf, o, c[0]); }
                    if let Some(o) = ls.field_offset("g") { write_f32_at(&mut buf, o, c[1]); }
                    if let Some(o) = ls.field_offset("b") { write_f32_at(&mut buf, o, c[2]); }
                }
            }
            write_large_bhead8(&mut out, "LA", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "MA" && (patch.material_base_color.is_some() || patch.material_metallic.is_some() || patch.material_roughness.is_some()) {
            let mut buf = slice.to_vec();
            if let Some(ms) = tpl.sdna.get_struct("Material") {
                if let Some(c) = patch.material_base_color {
                    if let Some(o) = ms.field_offset("r") { write_f32_at(&mut buf, o, c[0]); }
                    if let Some(o) = ms.field_offset("g") { write_f32_at(&mut buf, o, c[1]); }
                    if let Some(o) = ms.field_offset("b") { write_f32_at(&mut buf, o, c[2]); }
                }
                if let (Some(o), Some(m)) = (ms.field_offset("metallic"), patch.material_metallic) { write_f32_at(&mut buf, o, m); }
                if let (Some(o), Some(r)) = (ms.field_offset("roughness"), patch.material_roughness) { write_f32_at(&mut buf, o, r); }
            }
            write_large_bhead8(&mut out, "MA", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else if b.code == "SC" {
            let mut buf = slice.to_vec();
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.frs_sec"), patch.scene_fps) { write_i16_at(&mut buf, o, v); }
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.sfra"), patch.scene_frame_start) { write_i32_at(&mut buf, o, v); }
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.efra"), patch.scene_frame_end) { write_i32_at(&mut buf, o, v); }
            if let Some((rx, ry)) = patch.scene_res {
                if let Some(o) = tpl.sdna.field_path_offset("Scene", "r.xsch") { write_i32_at(&mut buf, o, rx); }
                if let Some(o) = tpl.sdna.field_path_offset("Scene", "r.ysch") { write_i32_at(&mut buf, o, ry); }
            }
            write_large_bhead8(&mut out, "SC", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else {
            write_large_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }

    Ok(out)
}

/// Pure-Rust RFC 8878 Zstandard frame encoder using Raw blocks (`Block_Type = 0`, `<= 128 KiB`).
/// Readable by Blender 5.2.2 LTS (`libzstd`) and our own pure-Rust `ruzstd` decoder. Zero `unsafe`.
pub fn wrap_zstd_raw_frame(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 128 * 1024;
    let mut out = Vec::with_capacity(data.len() + 64);
    // Zstd magic number: 0xFD2FB528
    out.extend_from_slice(&[0x28, 0xB5, 0x2F, 0xFD]);
    // Frame_Header_Descriptor: Single_Segment_Flag=1 (bit 5), FCS_Field_Size=2 (4 bytes, bits 7..6 = 10)
    out.push(0b1010_0000);
    // Frame_Content_Size (u32 LE)
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());

    let mut off = 0usize;
    if data.is_empty() {
        // Empty last raw block header = 0x000001
        out.extend_from_slice(&[0x01, 0x00, 0x00]);
        return out;
    }
    while off < data.len() {
        let end = (off + MAX_BLOCK).min(data.len());
        let chunk = &data[off..end];
        let last = if end == data.len() { 1u32 } else { 0u32 };
        // Block_Header (24-bit LE): bit 0 = Last_Block, bits 1..2 = Block_Type (0 = Raw), bits 3..23 = Block_Size
        let hdr = last | ((chunk.len() as u32) << 3);
        let b = hdr.to_le_bytes();
        out.extend_from_slice(&b[0..3]);
        out.extend_from_slice(chunk);
        off = end;
    }
    out
}

/// Write a Zstandard-compressed Blender 5.2.2 LTS `.blend` file (`BLENDER17-01v0502` wrapped in RFC 8878 Zstd).
pub fn write_scene_blend_zstd_v5(
    template_path: &Path,
    out_path: &Path,
    object_name: &str,
    mesh: &Mesh,
    transform: Transform,
    patch: &BlendScenePatch,
) -> Result<usize, AetherError> {
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let raw = write_blend_inner(&tpl, object_name, mesh, transform, patch)?;
    let zstd_bytes = wrap_zstd_raw_frame(&raw);
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &zstd_bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(zstd_bytes.len())
}

/// Specification for one mesh object emitted by [`write_multi_mesh_blend_v5`].
pub struct BlendMeshItem<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub transform: Transform,
}

#[allow(clippy::too_many_arguments)]
fn build_mesh_attr_blocks(
    sdna: &crate::SdnaSchema,
    mesh: &Mesh,
    attr_sdna_nr: i32,
    arr_sdna_nr: i32,
    alloc_ptr: &mut dyn FnMut() -> u64,
) -> Result<(i32, i32, i32, i32, u64, u64, i32, Vec<(i32, u64, i64, Vec<u8>)>), AetherError> {
    let attr_s = sdna.structs.get(attr_sdna_nr as usize).ok_or_else(|| AetherError::ParseError("Missing Attribute struct".into()))?;
    let arr_s = sdna.structs.get(arr_sdna_nr as usize).ok_or_else(|| AetherError::ParseError("Missing AttributeArray struct".into()))?;

    let mut edge_map: BTreeMap<[u32; 2], i32> = BTreeMap::new();
    let mut edges: Vec<[i32; 2]> = Vec::with_capacity(mesh.edges.len());
    for &[a, b] in &mesh.edges {
        let key = if a < b { [a, b] } else { [b, a] };
        let ei = edges.len() as i32;
        edge_map.entry(key).or_insert_with(|| {
            edges.push([a as i32, b as i32]);
            ei
        });
    }
    let mut poly_offsets: Vec<i32> = Vec::with_capacity(mesh.faces.len() + 1);
    let mut corner_verts: Vec<i32> = Vec::new();
    let mut corner_edges: Vec<i32> = Vec::new();
    poly_offsets.push(0);
    for f in &mesh.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            let key = if a < b { [a, b] } else { [b, a] };
            let ei = *edge_map.entry(key).or_insert_with(|| {
                let id = edges.len() as i32;
                edges.push([a as i32, b as i32]);
                id
            });
            corner_verts.push(a as i32);
            corner_edges.push(ei);
        }
        poly_offsets.push(corner_verts.len() as i32);
    }

    let pos_bytes: Vec<u8> = mesh.vertices.iter().flat_map(|v| {
        let mut b = [0u8; 12];
        b[0..4].copy_from_slice(&(v[0] as f32).to_le_bytes());
        b[4..8].copy_from_slice(&(v[1] as f32).to_le_bytes());
        b[8..12].copy_from_slice(&(v[2] as f32).to_le_bytes());
        b
    }).collect();
    let edge_bytes: Vec<u8> = edges.iter().flat_map(|e| {
        let mut b = [0u8; 8];
        b[0..4].copy_from_slice(&e[0].to_le_bytes());
        b[4..8].copy_from_slice(&e[1].to_le_bytes());
        b
    }).collect();
    let cv_bytes: Vec<u8> = corner_verts.iter().flat_map(|x| x.to_le_bytes()).collect();
    let ce_bytes: Vec<u8> = corner_edges.iter().flat_map(|x| x.to_le_bytes()).collect();
    let po_bytes: Vec<u8> = poly_offsets.iter().flat_map(|x| x.to_le_bytes()).collect();

    let p_poly_off = alloc_ptr();
    let p_attrs_arr = alloc_ptr();
    let mut attr_defs: Vec<(&str, i16, i8, i64, &[u8])> = vec![
        ("position", 7, 0, mesh.vertices.len() as i64, &pos_bytes),
        (".edge_verts", 4, 1, edges.len() as i64, &edge_bytes),
        (".corner_vert", 3, 3, corner_verts.len() as i64, &cv_bytes),
        (".corner_edge", 3, 3, corner_edges.len() as i64, &ce_bytes),
    ];

    // Float2 on the corner domain is Blender's native UV representation.
    let mut uv_bytes = Vec::<Vec<u8>>::new();
    let mut layer_names=std::collections::BTreeSet::new();
    for layer in &mesh.uv_layers {
        if layer.name.is_empty() || layer.name.len()>63 || layer.name.starts_with('.')
            || layer.name=="position" || layer.name.contains('\0') || !layer_names.insert(&layer.name)
            || layer.face_corner_uvs.len()!=mesh.faces.len()
            || layer.face_corner_uvs.iter().zip(&mesh.faces).any(|(row,f)|row.len()!=f.vertices.len())
            || layer.face_corner_uvs.iter().flatten().flatten().any(|v|!v.is_finite()){
            return Err(AetherError::InvalidInput("Invalid UV layer or corner count".into()));
        }
        uv_bytes.push(layer.face_corner_uvs.iter().flatten().flatten().flat_map(|x|x.to_le_bytes()).collect());
    }
    for (layer,buf) in mesh.uv_layers.iter().zip(&uv_bytes){
        attr_defs.push((&layer.name,6,3,corner_verts.len() as i64,buf));
    }
    let sharp:Vec<u8>=mesh.faces.iter().map(|f|u8::from(!f.smooth)).collect();
    if sharp.contains(&1){attr_defs.push(("sharp_face",0,2,mesh.faces.len() as i64,&sharp));}

    let attr_stride = attr_s.size;
    let attr_name_off = attr_s.field_offset("name").unwrap_or(0);
    let attr_dt_off = attr_s.field_offset("data_type").unwrap_or(8);
    let attr_dom_off = attr_s.field_offset("domain").unwrap_or(10);
    let attr_st_off = attr_s.field_offset("storage_type").unwrap_or(11);
    let attr_data_off = attr_s.field_offset("data").unwrap_or(16);

    let arr_size = arr_s.size;
    let arr_data_off = arr_s.field_offset("data").unwrap_or(0);
    let arr_cnt_off = arr_s.field_offset("size").unwrap_or(16);
    let arr_single_off = arr_s.field_offset("is_single").unwrap_or(24);

    let mut attr_struct_buf = vec![0u8; attr_stride * attr_defs.len()];
    let mut extra_blocks: Vec<(i32, u64, i64, Vec<u8>)> = Vec::new();
    extra_blocks.push((0, p_poly_off, 1, po_bytes));

    for (i, &(aname, dtype, dom, count, pay)) in attr_defs.iter().enumerate() {
        let p_name = alloc_ptr();
        let p_arr = alloc_ptr();
        let p_pay = alloc_ptr();
        let mut name_c = aname.as_bytes().to_vec();
        name_c.push(0);
        extra_blocks.push((0, p_name, 1, name_c));
        let mut arr_buf = vec![0u8; arr_size];
        write_u64_at(&mut arr_buf, arr_data_off, p_pay);
        arr_buf[arr_cnt_off..arr_cnt_off + 8].copy_from_slice(&count.to_le_bytes());
        arr_buf[arr_single_off] = 0;
        extra_blocks.push((arr_sdna_nr, p_arr, 1, arr_buf));
        extra_blocks.push((0, p_pay, 1, pay.to_vec()));
        let base = i * attr_stride;
        write_u64_at(&mut attr_struct_buf, base + attr_name_off, p_name);
        attr_struct_buf[base + attr_dt_off..base + attr_dt_off + 2].copy_from_slice(&dtype.to_le_bytes());
        attr_struct_buf[base + attr_dom_off] = dom as u8;
        attr_struct_buf[base + attr_st_off] = 0;
        write_u64_at(&mut attr_struct_buf, base + attr_data_off, p_arr);
    }
    extra_blocks.push((attr_sdna_nr, p_attrs_arr, attr_defs.len() as i64, attr_struct_buf));

    Ok((
        mesh.vertices.len() as i32,
        edges.len() as i32,
        mesh.faces.len() as i32,
        corner_verts.len() as i32,
        p_poly_off,
        p_attrs_arr,
        attr_defs.len() as i32,
        extra_blocks,
    ))
}

/// Write a multi-object Blender 5.2.2 LTS `.blend` file (`BLENDER17-01v0502`, optional RFC 8878 Zstd).
/// Clones the template `ME`/`OB` pair and appends `CollectionObject` nodes to `Scene.master_collection.gobject`
/// so Blender 5.2.2 LTS loads every mesh object independently with exact transforms.
pub fn write_multi_mesh_blend_v5(
    template_path: &Path,
    out_path: &Path,
    items: &[BlendMeshItem<'_>],
    patch: &BlendScenePatch,
    compress_zstd: bool,
) -> Result<usize, AetherError> {
    if items.is_empty() {
        return Err(AetherError::InvalidInput("write_multi_mesh_blend_v5 requires at least 1 mesh item".into()));
    }
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }

    let me_s = tpl.sdna.get_struct("Mesh").ok_or_else(|| AetherError::ParseError("Missing Mesh struct".into()))?;
    let ob_s = tpl.sdna.get_struct("Object").ok_or_else(|| AetherError::ParseError("Missing Object struct".into()))?;
    let col_s = tpl.sdna.get_struct("Collection").ok_or_else(|| AetherError::ParseError("Missing Collection struct".into()))?;
    let cob_idx = tpl.sdna.struct_by_name.get("CollectionObject").copied().ok_or_else(|| AetherError::ParseError("Missing CollectionObject struct".into()))?;
    let cob_s = &tpl.sdna.structs[cob_idx];
    let attr_idx = tpl.sdna.struct_by_name.get("Attribute").copied().unwrap_or(0);
    let arr_idx = tpl.sdna.struct_by_name.get("AttributeArray").copied().unwrap_or(0);

    let off_id_name = tpl.sdna.field_path_offset("ID", "name").unwrap_or(0);
    let off_totvert = me_s.field_offset("totvert").unwrap_or(432);
    let off_totedge = me_s.field_offset("totedge").unwrap_or(436);
    let off_totpoly = me_s.field_offset("totpoly").unwrap_or(440);
    let off_totloop = me_s.field_offset("totloop").unwrap_or(444);
    let off_poly_idx = me_s.field_offset("poly_offset_indices").unwrap_or(448);
    let off_attrs_ptr = tpl.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes").unwrap_or(456);
    let off_attrs_num = tpl.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes_num").unwrap_or(464);
    let off_ob_data = ob_s.field_offset("data").unwrap_or(0);
    let off_master_col = tpl.sdna.field_path_offset("Scene", "master_collection").ok_or_else(|| AetherError::ParseError("Missing Scene.master_collection".into()))?;
    let off_col_gobject = col_s.field_offset("gobject").ok_or_else(|| AetherError::ParseError("Missing Collection.gobject".into()))?;
    let off_cob_next = cob_s.field_offset("next").unwrap_or(0);
    let off_cob_prev = cob_s.field_offset("prev").unwrap_or(8);
    let off_cob_ob = cob_s.field_offset("ob").unwrap_or(16);

    let tpl_me = tpl.blocks.iter().find(|b| b.code == "ME").ok_or_else(|| AetherError::ParseError("Missing ME block in template".into()))?;
    let target_me_ptr = tpl_me.old_ptr;
    let tpl_ob = tpl.blocks.iter().find(|b| {
        if b.code != "OB" { return false; }
        let Some(sl) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { return false };
        sl.len() >= off_ob_data + 8 && u64::from_le_bytes(sl[off_ob_data..off_ob_data + 8].try_into().unwrap()) == target_me_ptr
    }).ok_or_else(|| AetherError::ParseError("Missing matching OB block in template".into()))?;

    let tpl_sc = tpl.blocks.iter().find(|b| b.code == "SC").ok_or_else(|| AetherError::ParseError("Missing SC block".into()))?;
    let sc_sl = &tpl.raw[tpl_sc.data_offset..tpl_sc.data_offset + tpl_sc.len];
    let master_col_ptr = u64::from_le_bytes(sc_sl[off_master_col..off_master_col + 8].try_into().unwrap());
    let tpl_col_block = tpl.blocks.iter().find(|b| b.old_ptr == master_col_ptr).ok_or_else(|| AetherError::ParseError("Missing master_collection block".into()))?;
    let col_sl = &tpl.raw[tpl_col_block.data_offset..tpl_col_block.data_offset + tpl_col_block.len];
    let orig_last_cob = u64::from_le_bytes(col_sl[off_col_gobject + 8..off_col_gobject + 16].try_into().unwrap());

    let mut next_ptr = 0x00F0_B000_0000_1000_u64;
    let mut alloc_ptr = || -> u64 {
        let p = next_ptr;
        next_ptr += 0x100;
        p
    };

    // Build extra ME, OB, and CollectionObject blocks for items[1..]
    let mut extra_me_blocks: Vec<(u64, Vec<u8>, Vec<(i32, u64, i64, Vec<u8>)>)> = Vec::new();
    let mut extra_ob_blocks: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut extra_cobs: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut prev_cob_ptr = orig_last_cob;
    let mut first_new_cob_ptr = 0u64;

    let tpl_me_slice = &tpl.raw[tpl_me.data_offset..tpl_me.data_offset + tpl_me.len];
    let tpl_ob_slice = &tpl.raw[tpl_ob.data_offset..tpl_ob.data_offset + tpl_ob.len];
    let tpl_cob_tmpl = tpl.blocks.iter().find(|b| b.old_ptr == orig_last_cob)
        .and_then(|b| tpl.raw.get(b.data_offset..b.data_offset + b.len))
        .map(|s| s.to_vec())
        .unwrap_or_else(|| vec![0u8; cob_s.size]);

    let make_me_buf = |name: &str, m: &Mesh, alloc: &mut dyn FnMut() -> u64| -> Result<(Vec<u8>, Vec<(i32, u64, i64, Vec<u8>)>), AetherError> {
        let (nv, ne, np, nl, p_po, p_at, nat, eb) = build_mesh_attr_blocks(&tpl.sdna, m, attr_idx as i32, arr_idx as i32, alloc)?;
        let mut me_buf = tpl_me_slice.to_vec();
        write_id_name(&mut me_buf, off_id_name, "ME", name);
        write_i32_at(&mut me_buf, off_totvert, nv);
        write_i32_at(&mut me_buf, off_totedge, ne);
        write_i32_at(&mut me_buf, off_totpoly, np);
        write_i32_at(&mut me_buf, off_totloop, nl);
        write_u64_at(&mut me_buf, off_poly_idx, p_po);
        write_u64_at(&mut me_buf, off_attrs_ptr, p_at);
        write_i32_at(&mut me_buf, off_attrs_num, nat);
        for cd_name in ["vdata", "edata", "pdata", "ldata"] {
            if let Some(off) = me_s.field_offset(cd_name) {
                if let Some(cd_s) = tpl.sdna.get_struct("CustomData") {
                    if let Some(lo) = cd_s.field_offset("layers") { write_u64_at(&mut me_buf, off + lo, 0); }
                    if let Some(to) = cd_s.field_offset("totlayer") { write_i32_at(&mut me_buf, off + to, 0); }
                    if let Some(mo) = cd_s.field_offset("maxlayer") { write_i32_at(&mut me_buf, off + mo, 0); }
                }
            }
        }
        Ok((me_buf, eb))
    };

    let (first_me_buf, first_extra) = make_me_buf(items[0].name, items[0].mesh, &mut alloc_ptr)?;

    for item in &items[1..] {
        let p_me = alloc_ptr();
        let p_ob = alloc_ptr();
        let p_cob = alloc_ptr();
        let (me_buf, eb) = make_me_buf(item.name, item.mesh, &mut alloc_ptr)?;
        extra_me_blocks.push((p_me, me_buf, eb));

        let mut ob_buf = tpl_ob_slice.to_vec();
        write_id_name(&mut ob_buf, off_id_name, "OB", item.name);
        write_u64_at(&mut ob_buf, off_ob_data, p_me);
        if let Some(lo) = ob_s.field_offset("loc") { write_f32x3_at(&mut ob_buf, lo, item.transform.location); }
        if let Some(ro) = ob_s.field_offset("rot") { write_f32x3_at(&mut ob_buf, ro, item.transform.rotation_euler); }
        if let Some(so) = ob_s.field_offset("scale").or_else(|| ob_s.field_offset("size")) { write_f32x3_at(&mut ob_buf, so, item.transform.scale); }
        // Clear modifiers / constraints / mat pointers on clones to avoid dangling ID/list pointers
        if let Some(mo) = ob_s.field_offset("modifiers") {
            write_u64_at(&mut ob_buf, mo, 0);
            write_u64_at(&mut ob_buf, mo + 8, 0);
        }
        extra_ob_blocks.push((p_ob, ob_buf));

        let mut cob = tpl_cob_tmpl.clone();
        write_u64_at(&mut cob, off_cob_next, 0);
        write_u64_at(&mut cob, off_cob_prev, prev_cob_ptr);
        write_u64_at(&mut cob, off_cob_ob, p_ob);
        if first_new_cob_ptr == 0 {
            first_new_cob_ptr = p_cob;
        } else if let Some((_, prev_buf)) = extra_cobs.last_mut() {
            write_u64_at(prev_buf, off_cob_next, p_cob);
        }
        prev_cob_ptr = p_cob;
        extra_cobs.push((p_cob, cob));
    }

    let final_last_cob = if extra_cobs.is_empty() { orig_last_cob } else { prev_cob_ptr };
    let mut out = Vec::with_capacity(tpl.raw.len() + 16384);
    out.extend_from_slice(b"BLENDER17-01v0502");

    for b in &tpl.blocks {
        let Some(slice) = tpl.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if b.old_ptr == tpl_me.old_ptr {
            write_large_bhead8(&mut out, "ME", b.sdna_nr, b.old_ptr, &first_me_buf, b.nr);
            for (sn, ptr, nr, pay) in &first_extra {
                write_large_bhead8(&mut out, "DATA", *sn, *ptr, pay, *nr);
            }
            for (p_me, m_buf, eb) in &extra_me_blocks {
                write_large_bhead8(&mut out, "ME", b.sdna_nr, *p_me, m_buf, 1);
                for (sn, ptr, nr, pay) in eb {
                    write_large_bhead8(&mut out, "DATA", *sn, *ptr, pay, *nr);
                }
            }
        } else if b.old_ptr == tpl_ob.old_ptr {
            let mut ob_buf = slice.to_vec();
            write_id_name(&mut ob_buf, off_id_name, "OB", items[0].name);
            if let Some(lo) = ob_s.field_offset("loc") { write_f32x3_at(&mut ob_buf, lo, items[0].transform.location); }
            if let Some(ro) = ob_s.field_offset("rot") { write_f32x3_at(&mut ob_buf, ro, items[0].transform.rotation_euler); }
            if let Some(so) = ob_s.field_offset("scale").or_else(|| ob_s.field_offset("size")) { write_f32x3_at(&mut ob_buf, so, items[0].transform.scale); }
            write_large_bhead8(&mut out, "OB", b.sdna_nr, b.old_ptr, &ob_buf, b.nr);
            for (p_ob, o_buf) in &extra_ob_blocks {
                write_large_bhead8(&mut out, "OB", b.sdna_nr, *p_ob, o_buf, 1);
            }
        } else if b.old_ptr == master_col_ptr && !extra_cobs.is_empty() {
            let mut cbuf = slice.to_vec();
            write_u64_at(&mut cbuf, off_col_gobject + 8, final_last_cob);
            write_large_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, &cbuf, b.nr);
        } else if b.old_ptr == orig_last_cob && !extra_cobs.is_empty() {
            let mut cbuf = slice.to_vec();
            write_u64_at(&mut cbuf, off_cob_next, first_new_cob_ptr);
            write_large_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, &cbuf, b.nr);
            for (p_cob, cob_buf) in &extra_cobs {
                write_large_bhead8(&mut out, "DATA", cob_idx as i32, *p_cob, cob_buf, 1);
            }
        } else if b.code == "SC" {
            let mut buf = slice.to_vec();
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.frs_sec"), patch.scene_fps) { write_i16_at(&mut buf, o, v); }
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.sfra"), patch.scene_frame_start) { write_i32_at(&mut buf, o, v); }
            if let (Some(o), Some(v)) = (tpl.sdna.field_path_offset("Scene", "r.efra"), patch.scene_frame_end) { write_i32_at(&mut buf, o, v); }
            if let Some((rx, ry)) = patch.scene_res {
                if let Some(o) = tpl.sdna.field_path_offset("Scene", "r.xsch") { write_i32_at(&mut buf, o, rx); }
                if let Some(o) = tpl.sdna.field_path_offset("Scene", "r.ysch") { write_i32_at(&mut buf, o, ry); }
            }
            write_large_bhead8(&mut out, "SC", b.sdna_nr, b.old_ptr, &buf, b.nr);
        } else {
            write_large_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }

    let final_bytes = if compress_zstd { wrap_zstd_raw_frame(&out) } else { out };
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &final_bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(final_bytes.len())
}

/// Live Blender 5.2.2 LTS `ModifierData` descriptors emitted directly into `Object.modifiers`.
#[derive(Debug, Clone)]
pub enum BlendModItem<'a> {
    Subsurf { name: &'a str, levels: i16, render_levels: i16 },
    Bevel { name: &'a str, width: f32, segments: i32 },
    Mirror { name: &'a str, use_x: bool, use_y: bool, use_z: bool, merge_threshold: f32 },
    Solidify { name: &'a str, thickness: f32, offset_fac: f32 },
    Array { name: &'a str, count: i32, relative_offset: [f32; 3] },
}

/// Write a Blender 5.2.2 LTS `.blend` file (`BLENDER17-01v0502`) containing `mesh`, `transform`,
/// and a live doubly-linked `Object.modifiers` stack (`SubsurfModifierData` / `BevelModifierData`),
/// synthesized purely from the template's `DNA1` SDNA layout.
pub fn write_mesh_with_modifiers_blend_v5(
    template_path: &Path,
    out_path: &Path,
    object_name: &str,
    mesh: &Mesh,
    transform: Transform,
    mods: &[BlendModItem<'_>],
    compress_zstd: bool,
) -> Result<usize, AetherError> {
    let tpl = BlendFile::open(template_path)?;
    if tpl.header.bhead_format != BHeadFormat::LargeBHead8 {
        return Err(AetherError::InvalidInput("Template .blend must use BLENDER17 / LargeBHead8 format".into()));
    }
    let ob_s = tpl.sdna.get_struct("Object").ok_or_else(|| AetherError::ParseError("Missing Object struct".into()))?;
    let md_s = tpl.sdna.get_struct("ModifierData").ok_or_else(|| AetherError::ParseError("Missing ModifierData struct".into()))?;
    let off_md_next = md_s.field_offset("next").unwrap_or(0);
    let off_md_prev = md_s.field_offset("prev").unwrap_or(8);
    let off_md_type = md_s.field_offset("type").unwrap_or(16);
    let off_md_mode = md_s.field_offset("mode").unwrap_or(20);
    let off_md_flag = md_s.field_offset("flag").unwrap_or(28);
    let off_md_expand = md_s.field_offset("ui_expand_flag").unwrap_or(30);
    let off_md_uid = md_s.field_offset("persistent_uid").unwrap_or(36);
    let off_md_name = md_s.field_offset("name").unwrap_or(40);
    let off_ob_mods = ob_s.field_offset("modifiers").ok_or_else(|| AetherError::ParseError("Missing Object.modifiers".into()))?;
    let off_ob_data = ob_s.field_offset("data").unwrap_or(0);

    let sub_idx = *tpl.sdna.struct_by_name.get("SubsurfModifierData").ok_or_else(|| AetherError::ParseError("Missing SubsurfModifierData".into()))?;
    let bev_idx = *tpl.sdna.struct_by_name.get("BevelModifierData").ok_or_else(|| AetherError::ParseError("Missing BevelModifierData".into()))?;
    let mir_idx = *tpl.sdna.struct_by_name.get("MirrorModifierData").ok_or_else(|| AetherError::ParseError("Missing MirrorModifierData".into()))?;
    let sol_idx = *tpl.sdna.struct_by_name.get("SolidifyModifierData").ok_or_else(|| AetherError::ParseError("Missing SolidifyModifierData".into()))?;
    let arr_idx = *tpl.sdna.struct_by_name.get("ArrayModifierData").ok_or_else(|| AetherError::ParseError("Missing ArrayModifierData".into()))?;
    let sub_s = &tpl.sdna.structs[sub_idx];
    let bev_s = &tpl.sdna.structs[bev_idx];
    let mir_s = &tpl.sdna.structs[mir_idx];
    let sol_s = &tpl.sdna.structs[sol_idx];
    let arr_s = &tpl.sdna.structs[arr_idx];

    // Write base single-mesh blend first into memory via `write_blend_inner`, then splice `ModifierData` blocks cleanly.
    let base_bytes = write_blend_inner(&tpl, object_name, mesh, transform, &BlendScenePatch::default())?;
    let base = BlendFile::from_bytes(&base_bytes)?;

    let mut next_ptr = base.blocks.iter().map(|b| b.old_ptr).max().unwrap_or(0x4000_0000_0000_0000) + 0x10000;
    let mut alloc_ptr = || {
        let p = next_ptr;
        next_ptr += 0x100;
        p
    };

    let write_cstr64 = |buf: &mut [u8], off: usize, s: &str| {
        let sl = &mut buf[off..off + 64];
        sl.fill(0);
        let n = s.len().min(63);
        sl[..n].copy_from_slice(&s.as_bytes()[..n]);
    };

    let mut mod_blocks: Vec<(i32, u64, Vec<u8>)> = Vec::with_capacity(mods.len());
    for (i, item) in mods.iter().enumerate() {
        let ptr = alloc_ptr();
        match *item {
            BlendModItem::Subsurf { name, levels, render_levels } => {
                let mut buf = vec![0u8; sub_s.size];
                write_i32_at(&mut buf, off_md_type, 1);
                write_i32_at(&mut buf, off_md_mode, 7);
                write_i16_at(&mut buf, off_md_flag, 1);
                write_i16_at(&mut buf, off_md_expand, 1);
                write_i32_at(&mut buf, off_md_uid, 1000 + i as i32);
                write_cstr64(&mut buf, off_md_name, name);
                if let Some(o) = sub_s.field_offset("levels") { write_i16_at(&mut buf, o, levels); }
                if let Some(o) = sub_s.field_offset("renderLevels") { write_i16_at(&mut buf, o, render_levels); }
                if let Some(o) = sub_s.field_offset("flags") { write_i16_at(&mut buf, o, 20); }
                if let Some(o) = sub_s.field_offset("uv_smooth") { write_i16_at(&mut buf, o, 4); }
                if let Some(o) = sub_s.field_offset("quality") { write_i16_at(&mut buf, o, 3); }
                if let Some(o) = sub_s.field_offset("adaptive_pixel_size") { write_f32_at(&mut buf, o, 1.0); }
                if let Some(o) = sub_s.field_offset("adaptive_object_edge_length") { write_f32_at(&mut buf, o, 0.01); }
                mod_blocks.push((sub_idx as i32, ptr, buf));
            }
            BlendModItem::Bevel { name, width, segments } => {
                let mut buf = vec![0u8; bev_s.size];
                write_i32_at(&mut buf, off_md_type, 24);
                write_i32_at(&mut buf, off_md_mode, 7);
                write_i16_at(&mut buf, off_md_flag, 1);
                write_i16_at(&mut buf, off_md_expand, 1);
                write_i32_at(&mut buf, off_md_uid, 1000 + i as i32);
                write_cstr64(&mut buf, off_md_name, name);
                if let Some(o) = bev_s.field_offset("value") { write_f32_at(&mut buf, o, width); }
                if let Some(o) = bev_s.field_offset("res") { write_i32_at(&mut buf, o, segments); }
                if let Some(o) = bev_s.field_offset("lim_flags") { write_i16_at(&mut buf, o, 8); }
                if let Some(o) = bev_s.field_offset("mat") { write_i16_at(&mut buf, o, -1); }
                if let Some(o) = bev_s.field_offset("profile") { write_f32_at(&mut buf, o, 0.5); }
                if let Some(o) = bev_s.field_offset("bevel_angle") { write_f32_at(&mut buf, o, 30.0_f32.to_radians()); }
                if let Some(o) = bev_s.field_offset("spread") { write_f32_at(&mut buf, o, 0.1); }
                mod_blocks.push((bev_idx as i32, ptr, buf));
            }
            BlendModItem::Mirror { name, use_x, use_y, use_z, merge_threshold } => {
                let mut buf = vec![0u8; mir_s.size];
                write_i32_at(&mut buf, off_md_type, 5);
                write_i32_at(&mut buf, off_md_mode, 7);
                write_i16_at(&mut buf, off_md_flag, 1);
                write_i16_at(&mut buf, off_md_expand, 1);
                write_i32_at(&mut buf, off_md_uid, 1000 + i as i32);
                write_cstr64(&mut buf, off_md_name, name);
                // MOD_MIR_AXIS_X = 8, Y = 16, Z = 32, MOD_MIR_CLIPPING = 64 (default 72 = X + CLIPPING? X=8, MERGE=64!)
                let mut mflag: i16 = 64;
                if use_x { mflag |= 8; }
                if use_y { mflag |= 16; }
                if use_z { mflag |= 32; }
                if let Some(o) = mir_s.field_offset("flag") { write_i16_at(&mut buf, o, mflag); }
                if let Some(o) = mir_s.field_offset("tolerance") { write_f32_at(&mut buf, o, merge_threshold); }
                if let Some(o) = mir_s.field_offset("bisect_threshold") { write_f32_at(&mut buf, o, 0.001); }
                if let Some(o) = mir_s.field_offset("use_correct_order_on_merge") { buf[o] = 1; }
                mod_blocks.push((mir_idx as i32, ptr, buf));
            }
            BlendModItem::Solidify { name, thickness, offset_fac } => {
                let mut buf = vec![0u8; sol_s.size];
                write_i32_at(&mut buf, off_md_type, 33);
                write_i32_at(&mut buf, off_md_mode, 7);
                write_i16_at(&mut buf, off_md_flag, 1);
                write_i16_at(&mut buf, off_md_expand, 1);
                write_i32_at(&mut buf, off_md_uid, 1000 + i as i32);
                write_cstr64(&mut buf, off_md_name, name);
                if let Some(o) = sol_s.field_offset("offset") { write_f32_at(&mut buf, o, thickness); }
                if let Some(o) = sol_s.field_offset("offset_fac") { write_f32_at(&mut buf, o, offset_fac); }
                if let Some(o) = sol_s.field_offset("nonmanifold_offset_mode") { buf[o] = 2; }
                if let Some(o) = sol_s.field_offset("flag") { write_i32_at(&mut buf, o, 1); }
                if let Some(o) = sol_s.field_offset("merge_tolerance") { write_f32_at(&mut buf, o, 0.0001); }
                mod_blocks.push((sol_idx as i32, ptr, buf));
            }
            BlendModItem::Array { name, count, relative_offset } => {
                let mut buf = vec![0u8; arr_s.size];
                write_i32_at(&mut buf, off_md_type, 12);
                write_i32_at(&mut buf, off_md_mode, 7);
                write_i16_at(&mut buf, off_md_flag, 1);
                write_i16_at(&mut buf, off_md_expand, 1);
                write_i32_at(&mut buf, off_md_uid, 1000 + i as i32);
                write_cstr64(&mut buf, off_md_name, name);
                if let Some(o) = arr_s.field_offset("scale") {
                    write_f32_at(&mut buf, o, relative_offset[0]);
                    write_f32_at(&mut buf, o + 4, relative_offset[1]);
                    write_f32_at(&mut buf, o + 8, relative_offset[2]);
                }
                if let Some(o) = arr_s.field_offset("merge_dist") { write_f32_at(&mut buf, o, 0.01); }
                if let Some(o) = arr_s.field_offset("offset_type") { write_i32_at(&mut buf, o, 2); }
                if let Some(o) = arr_s.field_offset("count") { write_i32_at(&mut buf, o, count); }
                mod_blocks.push((arr_idx as i32, ptr, buf));
            }
        }
    }
    let n_mods = mod_blocks.len();
    for i in 0..n_mods {
        let prev = if i == 0 { 0 } else { mod_blocks[i - 1].1 };
        let next = if i + 1 == n_mods { 0 } else { mod_blocks[i + 1].1 };
        write_u64_at(&mut mod_blocks[i].2, off_md_next, next);
        write_u64_at(&mut mod_blocks[i].2, off_md_prev, prev);
    }

    let me_ptrs: std::collections::BTreeSet<u64> = base.blocks.iter().filter(|b| b.code == "ME").map(|b| b.old_ptr).collect();
    let target_ob_ptr = base.blocks.iter().find(|b| {
        if b.code != "OB" { return false; }
        base.raw.get(b.data_offset..b.data_offset + b.len)
            .and_then(|d| d.get(off_ob_data..off_ob_data + 8))
            .map(|s| me_ptrs.contains(&u64::from_le_bytes(s.try_into().unwrap())))
            .unwrap_or(false)
    }).map(|b| b.old_ptr).unwrap_or(0);

    let mut out = Vec::with_capacity(base.raw.len() + 2048);
    out.extend_from_slice(b"BLENDER17-01v0502");
    for b in &base.blocks {
        let Some(slice) = base.raw.get(b.data_offset..b.data_offset + b.len) else { continue };
        if b.old_ptr == target_ob_ptr && !mod_blocks.is_empty() {
            let mut ob_buf = slice.to_vec();
            write_u64_at(&mut ob_buf, off_ob_mods, mod_blocks[0].1);
            write_u64_at(&mut ob_buf, off_ob_mods + 8, mod_blocks[n_mods - 1].1);
            write_large_bhead8(&mut out, "OB", b.sdna_nr, b.old_ptr, &ob_buf, b.nr);
            for (sn, ptr, buf) in &mod_blocks {
                write_large_bhead8(&mut out, "DATA", *sn, *ptr, buf, 1);
            }
        } else {
            write_large_bhead8(&mut out, &b.code, b.sdna_nr, b.old_ptr, slice, b.nr);
        }
    }
    let final_bytes = if compress_zstd { wrap_zstd_raw_frame(&out) } else { out };
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(out_path, &final_bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
    Ok(final_bytes.len())
}

mod standalone;
pub use standalone::export_blend_scene;
mod scene_full;
pub use scene_full::ext141::{
    export_ext141_blend, BlendCurveSpec, BlendMetaBallSpec, BlendMetaElemSpec, BlendWorldSpec,
};
pub use scene_full::{
    export_full_blend_scene, BlendActionSpec, BlendArmatureSpec, BlendCameraSpec, BlendDriverSpec,
    BlendFCurveSpec, BlendFullScene, BlendGeoNodeTreeSpec, BlendGreasePencilSpec, BlendLightKind,
    BlendLightSpec, BlendLimitLocSpec, BlendMaterialSpec, BlendMeshSpec, BlendNlaStripSpec,
    BlendPoseChannelSpec,
};

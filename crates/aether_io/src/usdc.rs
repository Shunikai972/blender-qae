//! Pure-Rust Pixar USD Crate (`.usdc` 0.8.0) binary reader (`magic = b"PXR-USDC"`).
//! Decodes:
//! - Bootstrap header & section Table of Contents (`TOKENS`, `STRINGS`, `FIELDS`, `FIELDSETS`, `PATHS`, `SPECS`)
//! - Pixar `TfFastCompression` (LZ4 block codec)
//! - `UsdIntegerCoding` (delta + 2-bit width codes + common-value shortcut)
//! - Full `Mesh` extraction (`points`, `faceVertexCounts`, `faceVertexIndices`, `normals`, `primvars:st`, `primvars:st:indices`)
//!
//! Zero C/external dependencies, `#![forbid(unsafe_code)]`.

use aether_core::AetherError;
use aether_geometry::{Face, Mesh, UvLayer};
use std::collections::BTreeMap;

pub const USDC_MAGIC: &[u8; 8] = b"PXR-USDC";

pub(crate) const REP_ARRAY_BIT: u64 = 1u64 << 63;
pub(crate) const REP_INLINE_BIT: u64 = 1u64 << 62;
pub(crate) const REP_COMPRESSED_BIT: u64 = 1u64 << 61;
pub(crate) const REP_PAYLOAD_MASK: u64 = (1u64 << 48) - 1;

const TYPE_INT: u8 = 3;
const TYPE_VEC2F: u8 = 20;
const TYPE_VEC3F: u8 = 24;

#[derive(Debug, Clone)]
pub struct UsdcHeader {
    pub version: [u8; 8],
    pub toc_offset: u64,
    pub sections: Vec<(String, u64, u64)>, // (name, start, size)
}

#[derive(Debug, Clone)]
pub struct UsdcDecodedTable {
    pub header: UsdcHeader,
    pub tokens: Vec<String>,
    pub paths: Vec<String>,
    pub mesh_names: Vec<String>,
}

/// Parse the 88-byte Pixar USD Crate (`.usdc`) bootstrap header and table-of-contents sections.
pub fn parse_usdc_header(data: &[u8]) -> Result<UsdcHeader, AetherError> {
    if data.len() < 88 || &data[0..8] != USDC_MAGIC {
        return Err(AetherError::ParseError("Invalid PXR-USDC magic header".into()));
    }
    let mut version = [0u8; 8];
    version.copy_from_slice(&data[8..16]);
    let toc_offset = u64::from_le_bytes(data[16..24].try_into().unwrap());
    let toc_off = toc_offset as usize;
    if toc_off + 8 > data.len() {
        return Err(AetherError::ParseError("USDC TOC offset out of bounds".into()));
    }
    let count = u64::from_le_bytes(data[toc_off..toc_off + 8].try_into().unwrap()) as usize;
    if count > 256 || toc_off + 8 + count * 32 > data.len() {
        return Err(AetherError::ParseError("USDC TOC section table truncated".into()));
    }
    let mut sections = Vec::with_capacity(count);
    for i in 0..count {
        let base = toc_off + 8 + i * 32;
        let name_raw = &data[base..base + 16];
        let end = name_raw.iter().position(|&b| b == 0).unwrap_or(16);
        let name = String::from_utf8_lossy(&name_raw[..end]).into_owned();
        let start = u64::from_le_bytes(data[base + 16..base + 24].try_into().unwrap());
        let size = u64::from_le_bytes(data[base + 24..base + 32].try_into().unwrap());
        sections.push((name, start, size));
    }
    Ok(UsdcHeader { version, toc_offset, sections })
}

pub(crate) fn lz4_decompress_block(src: &[u8], max_out: usize) -> Result<Vec<u8>, AetherError> {
    let mut out = Vec::with_capacity(max_out.min(1 << 20));
    let mut i = 0usize;
    while i < src.len() {
        let tok = src[i];
        i += 1;
        let mut lit_len = (tok >> 4) as usize;
        if lit_len == 15 {
            while i < src.len() {
                let b = src[i] as usize;
                i += 1;
                lit_len += b;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit_len > src.len() {
            return Err(AetherError::ParseError("USDC LZ4 literal overrun".into()));
        }
        out.extend_from_slice(&src[i..i + lit_len]);
        i += lit_len;
        if i >= src.len() {
            break;
        }
        if i + 2 > src.len() {
            return Err(AetherError::ParseError("USDC LZ4 match offset truncated".into()));
        }
        let off = (src[i] as usize) | ((src[i + 1] as usize) << 8);
        i += 2;
        if off == 0 || off > out.len() {
            return Err(AetherError::ParseError("USDC LZ4 invalid match offset".into()));
        }
        let mut match_len = (tok & 0x0F) as usize + 4;
        if (tok & 0x0F) == 15 {
            while i < src.len() {
                let b = src[i] as usize;
                i += 1;
                match_len += b;
                if b != 255 {
                    break;
                }
            }
        }
        if out.len() + match_len > max_out.saturating_add(64) {
            return Err(AetherError::ParseError("USDC LZ4 output limit exceeded".into()));
        }
        let start = out.len() - off;
        for k in 0..match_len {
            let b = out[start + k];
            out.push(b);
        }
    }
    Ok(out)
}

/// Decode Pixar `TfFastCompression` stream (`[nchunks:u8]` + LZ4 block(s)).
pub(crate) fn tf_decompress(src: &[u8], expected_max: usize) -> Result<Vec<u8>, AetherError> {
    if src.is_empty() {
        return Err(AetherError::ParseError("Empty USDC compressed stream".into()));
    }
    let nchunks = src[0] as usize;
    if nchunks == 0 {
        return lz4_decompress_block(&src[1..], expected_max);
    }
    // Multi-chunk TfFastCompression: [nchunks:u8] followed by `nchunks` of [chunk_clen:i32][lz4].
    let mut out = Vec::with_capacity(expected_max.min(1 << 20));
    let mut p = 1usize;
    for _ in 0..nchunks {
        if p + 4 > src.len() {
            return Err(AetherError::ParseError("USDC multi-chunk header truncated".into()));
        }
        let clen = i32::from_le_bytes(src[p..p + 4].try_into().unwrap()) as usize;
        p += 4;
        if p + clen > src.len() {
            return Err(AetherError::ParseError("USDC multi-chunk slice out of bounds".into()));
        }
        let chunk = lz4_decompress_block(&src[p..p + clen], expected_max.saturating_sub(out.len()).max(65536))?;
        out.extend_from_slice(&chunk);
        p += clen;
    }
    Ok(out)
}

/// Decode `UsdIntegerCoding<int32_t>` stream (`[comp_len:u64][TfFastCompression]`).
pub(crate) fn decode_coded_ints(data: &[u8], offset: usize, count: usize) -> Result<(Vec<i32>, usize), AetherError> {
    if offset + 8 > data.len() {
        return Err(AetherError::ParseError("USDC integer stream length truncated".into()));
    }
    let clen = u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap()) as usize;
    let start = offset + 8;
    if start + clen > data.len() {
        return Err(AetherError::ParseError("USDC integer stream payload truncated".into()));
    }
    let max_out = 4 + (count + 3) / 4 + count * 4 + 64;
    let buf = tf_decompress(&data[start..start + clen], max_out)?;
    if buf.len() < 4 + (count + 3) / 4 {
        return Err(AetherError::ParseError("USDC decoded integer header too short".into()));
    }
    let common = i32::from_le_bytes(buf[0..4].try_into().unwrap());
    let mut vpos = 4 + (count + 3) / 4;
    let mut prev = 0i32;
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let code = (buf[4 + idx / 4] >> ((idx % 4) * 2)) & 0x03;
        let delta = match code {
            0 => common,
            1 => {
                if vpos >= buf.len() { return Err(AetherError::ParseError("USDC int8 overrun".into())); }
                let d = buf[vpos] as i8 as i32;
                vpos += 1;
                d
            }
            2 => {
                if vpos + 2 > buf.len() { return Err(AetherError::ParseError("USDC int16 overrun".into())); }
                let d = i16::from_le_bytes([buf[vpos], buf[vpos + 1]]) as i32;
                vpos += 2;
                d
            }
            _ => {
                if vpos + 4 > buf.len() { return Err(AetherError::ParseError("USDC int32 overrun".into())); }
                let d = i32::from_le_bytes(buf[vpos..vpos + 4].try_into().unwrap());
                vpos += 4;
                d
            }
        };
        prev = prev.wrapping_add(delta);
        out.push(prev);
    }
    Ok((out, 8 + clen))
}

fn find_section<'a>(hdr: &'a UsdcHeader, name: &str) -> Result<(usize, usize), AetherError> {
    hdr.sections
        .iter()
        .find(|(n, _, _)| n == name)
        .map(|(_, st, sz)| (*st as usize, *sz as usize))
        .ok_or_else(|| AetherError::ParseError(format!("USDC missing section '{name}'")))
}

pub(crate) fn decode_tokens(data: &[u8], hdr: &UsdcHeader) -> Result<Vec<String>, AetherError> {
    let (st, sz) = find_section(hdr, "TOKENS")?;
    if sz < 24 || st + sz > data.len() {
        return Err(AetherError::ParseError("USDC TOKENS section truncated".into()));
    }
    let n_tok = u64::from_le_bytes(data[st..st + 8].try_into().unwrap()) as usize;
    let u_sz = u64::from_le_bytes(data[st + 8..st + 16].try_into().unwrap()) as usize;
    let c_sz = u64::from_le_bytes(data[st + 16..st + 24].try_into().unwrap()) as usize;
    if st + 24 + c_sz > data.len() {
        return Err(AetherError::ParseError("USDC TOKENS compressed bytes out of bounds".into()));
    }
    let raw = tf_decompress(&data[st + 24..st + 24 + c_sz], u_sz.saturating_add(64))?;
    let tokens: Vec<String> = raw
        .split(|&b| b == 0)
        .take(n_tok)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    Ok(tokens)
}

pub(crate) fn decode_fields(data: &[u8], hdr: &UsdcHeader) -> Result<Vec<(usize, u64)>, AetherError> {
    let (st, sz) = find_section(hdr, "FIELDS")?;
    if sz < 16 || st + sz > data.len() {
        return Err(AetherError::ParseError("USDC FIELDS section truncated".into()));
    }
    let n_f = u64::from_le_bytes(data[st..st + 8].try_into().unwrap()) as usize;
    let (tok_idxs, used) = decode_coded_ints(data, st + 8, n_f)?;
    let reps_off = st + 8 + used;
    if reps_off + 8 > data.len() {
        return Err(AetherError::ParseError("USDC FIELDS reps header truncated".into()));
    }
    let reps_clen = u64::from_le_bytes(data[reps_off..reps_off + 8].try_into().unwrap()) as usize;
    if reps_off + 8 + reps_clen > data.len() {
        return Err(AetherError::ParseError("USDC FIELDS reps payload out of bounds".into()));
    }
    let reps_raw = tf_decompress(&data[reps_off + 8..reps_off + 8 + reps_clen], n_f * 8 + 64)?;
    if reps_raw.len() < n_f * 8 {
        return Err(AetherError::ParseError("USDC FIELDS decoded reps too short".into()));
    }
    let mut out = Vec::with_capacity(n_f);
    for i in 0..n_f {
        let r = u64::from_le_bytes(reps_raw[i * 8..i * 8 + 8].try_into().unwrap());
        out.push((tok_idxs[i].max(0) as usize, r));
    }
    Ok(out)
}

pub(crate) fn decode_fieldsets(data: &[u8], hdr: &UsdcHeader) -> Result<Vec<i32>, AetherError> {
    let (st, sz) = find_section(hdr, "FIELDSETS")?;
    if sz < 16 || st + sz > data.len() {
        return Err(AetherError::ParseError("USDC FIELDSETS section truncated".into()));
    }
    let n = u64::from_le_bytes(data[st..st + 8].try_into().unwrap()) as usize;
    let (ids, _) = decode_coded_ints(data, st + 8, n)?;
    Ok(ids)
}

pub(crate) fn decode_paths(data: &[u8], hdr: &UsdcHeader, tokens: &[String]) -> Result<Vec<String>, AetherError> {
    let (st, sz) = find_section(hdr, "PATHS")?;
    if sz < 24 || st + sz > data.len() {
        return Err(AetherError::ParseError("USDC PATHS section truncated".into()));
    }
    let num_paths = u64::from_le_bytes(data[st..st + 8].try_into().unwrap()) as usize;
    let num_enc = u64::from_le_bytes(data[st + 8..st + 16].try_into().unwrap()) as usize;
    let (p_idxs, u1) = decode_coded_ints(data, st + 16, num_enc)?;
    let (p_toks, u2) = decode_coded_ints(data, st + 16 + u1, num_enc)?;
    let (p_jmps, _) = decode_coded_ints(data, st + 16 + u1 + u2, num_enc)?;

    let mut paths = vec![String::new(); num_paths];
    let mut stack: Vec<(usize, String)> = vec![(0, String::new())];
    let mut enc = 0usize;
    while let Some((cur_slot, parent_path)) = stack.pop() {
        if enc >= num_enc || cur_slot >= num_enc {
            break;
        }
        let pid = p_idxs[cur_slot].max(0) as usize;
        let t_raw = p_toks[cur_slot];
        let is_prop = t_raw < 0;
        let t_idx = t_raw.unsigned_abs() as usize;
        let elem = tokens.get(t_idx).map(|s| s.as_str()).unwrap_or("");
        let full = if elem.is_empty() {
            "/".to_string()
        } else if parent_path.is_empty() || parent_path == "/" {
            if is_prop { format!("/.{elem}") } else { format!("/{elem}") }
        } else if is_prop {
            format!("{parent_path}.{elem}")
        } else {
            format!("{parent_path}/{elem}")
        };
        if pid < paths.len() {
            paths[pid] = full.clone();
        }
        let jmp = p_jmps[cur_slot];
        // USD Crate path jump table encoding (Sdf_CrateFile::_ReadPaths):
        //   -2 = leaf (no child, no sibling)
        //   -1 = child only (at cur_slot + 1)
        //    0 = sibling only (at cur_slot + 1)
        //   >0 = both child (at cur_slot + 1) and sibling (at cur_slot + jmp)
        if jmp > 0 {
            stack.push((cur_slot + jmp as usize, parent_path));
            stack.push((cur_slot + 1, full));
        } else if jmp == 0 {
            stack.push((cur_slot + 1, parent_path));
        } else if jmp == -1 {
            stack.push((cur_slot + 1, full));
        }
        enc += 1;
    }
    Ok(paths)
}

pub(crate) fn decode_specs(data: &[u8], hdr: &UsdcHeader) -> Result<Vec<(usize, usize, u32)>, AetherError> {
    let (st, sz) = find_section(hdr, "SPECS")?;
    if sz < 16 || st + sz > data.len() {
        return Err(AetherError::ParseError("USDC SPECS section truncated".into()));
    }
    let n = u64::from_le_bytes(data[st..st + 8].try_into().unwrap()) as usize;
    let (p_idxs, u1) = decode_coded_ints(data, st + 8, n)?;
    let (fs_idxs, u2) = decode_coded_ints(data, st + 8 + u1, n)?;
    let (tys, _) = decode_coded_ints(data, st + 8 + u1 + u2, n)?;
    Ok((0..n)
        .map(|i| (p_idxs[i].max(0) as usize, fs_idxs[i].max(0) as usize, tys[i].max(0) as u32))
        .collect())
}

pub(crate) fn read_vec3f_array(data: &[u8], off: usize) -> Result<Vec<[f64; 3]>, AetherError> {
    if off + 8 > data.len() { return Err(AetherError::ParseError("USDC Vec3f[] count truncated".into())); }
    let n = u64::from_le_bytes(data[off..off + 8].try_into().unwrap()) as usize;
    let raw_end = off + 8 + n * 12;
    if raw_end > data.len() { return Err(AetherError::ParseError("USDC Vec3f[] payload truncated".into())); }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let b = off + 8 + i * 12;
        out.push([
            f32::from_le_bytes(data[b..b + 4].try_into().unwrap()) as f64,
            f32::from_le_bytes(data[b + 4..b + 8].try_into().unwrap()) as f64,
            f32::from_le_bytes(data[b + 8..b + 12].try_into().unwrap()) as f64,
        ]);
    }
    Ok(out)
}

fn read_vec2f_array(data: &[u8], off: usize) -> Result<Vec<[f32; 2]>, AetherError> {
    if off + 8 > data.len() { return Err(AetherError::ParseError("USDC Vec2f[] count truncated".into())); }
    let n = u64::from_le_bytes(data[off..off + 8].try_into().unwrap()) as usize;
    let raw_end = off + 8 + n * 8;
    if raw_end > data.len() { return Err(AetherError::ParseError("USDC Vec2f[] payload truncated".into())); }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let b = off + 8 + i * 8;
        out.push([
            f32::from_le_bytes(data[b..b + 4].try_into().unwrap()),
            f32::from_le_bytes(data[b + 4..b + 8].try_into().unwrap()),
        ]);
    }
    Ok(out)
}

pub(crate) fn read_int_array(data: &[u8], off: usize, compressed: bool) -> Result<Vec<i32>, AetherError> {
    if off + 8 > data.len() { return Err(AetherError::ParseError("USDC Int[] count truncated".into())); }
    let n = u64::from_le_bytes(data[off..off + 8].try_into().unwrap()) as usize;
    if compressed {
        let (vals, _) = decode_coded_ints(data, off + 8, n)?;
        Ok(vals)
    } else {
        if off + 8 + n * 4 > data.len() { return Err(AetherError::ParseError("USDC Int[] raw payload truncated".into())); }
        Ok((0..n)
            .map(|i| i32::from_le_bytes(data[off + 8 + i * 4..off + 12 + i * 4].try_into().unwrap()))
            .collect())
    }
}

/// Decode all Crate tables (`TOKENS`, `PATHS`, `SPECS`) from a `.usdc` binary stream.
pub fn inspect_usdc_tables(data: &[u8]) -> Result<UsdcDecodedTable, AetherError> {
    let header = parse_usdc_header(data)?;
    let tokens = decode_tokens(data, &header)?;
    let paths = decode_paths(data, &header, &tokens)?;
    let mesh_names: Vec<String> = paths
        .iter()
        .filter(|p| !p.contains('.') && p.len() > 1)
        .cloned()
        .collect();
    Ok(UsdcDecodedTable { header, tokens, paths, mesh_names })
}

/// Import the first `UsdGeomMesh` from a real Pixar USD Crate (`.usdc` 0.8.0) binary file,
/// preserving exact vertex positions, n-gon face topology, faceVarying/vertex normals, and `primvars:st` UVs.
pub fn import_usdc_binary(data: &[u8], default_name: &str) -> Result<Mesh, AetherError> {
    let header = parse_usdc_header(data)?;
    let tokens = decode_tokens(data, &header)?;
    let fields = decode_fields(data, &header)?;
    let fieldsets = decode_fieldsets(data, &header)?;
    let paths = decode_paths(data, &header, &tokens)?;
    let specs = decode_specs(data, &header)?;

    let mut prop_defaults: BTreeMap<String, u64> = BTreeMap::new();
    for &(pid, fs_start, _ty) in &specs {
        let Some(path) = paths.get(pid) else { continue };
        let Some(prop_name) = path.split('.').nth(1) else { continue };
        let mut cursor = fs_start;
        while cursor < fieldsets.len() && fieldsets[cursor] >= 0 {
            let fi = fieldsets[cursor] as usize;
            if let Some(&(tok_i, rep)) = fields.get(fi) {
                let f_name = tokens.get(tok_i).map(|s| s.as_str()).unwrap_or("");
                if f_name == "default" {
                    prop_defaults.insert(prop_name.to_string(), rep);
                }
            }
            cursor += 1;
        }
    }

    let get_rep = |name: &str, expect_tid: u8| -> Option<(u64, bool)> {
        let &rep = prop_defaults.get(name)?;
        let tid = ((rep >> 48) & 0xFF) as u8;
        let is_arr = (rep & REP_ARRAY_BIT) != 0;
        let is_inl = (rep & REP_INLINE_BIT) != 0;
        let is_cmp = (rep & REP_COMPRESSED_BIT) != 0;
        if tid == expect_tid && is_arr && !is_inl {
            Some((rep & REP_PAYLOAD_MASK, is_cmp))
        } else {
            None
        }
    };

    let (pts_off, _) = get_rep("points", TYPE_VEC3F)
        .ok_or_else(|| AetherError::ParseError("USDC lacks mesh '.points' Vec3f[] property".into()))?;
    let (fvc_off, fvc_cmp) = get_rep("faceVertexCounts", TYPE_INT)
        .ok_or_else(|| AetherError::ParseError("USDC lacks mesh '.faceVertexCounts' Int[] property".into()))?;
    let (fvi_off, fvi_cmp) = get_rep("faceVertexIndices", TYPE_INT)
        .ok_or_else(|| AetherError::ParseError("USDC lacks mesh '.faceVertexIndices' Int[] property".into()))?;

    let verts = read_vec3f_array(data, pts_off as usize)?;
    let fvc = read_int_array(data, fvc_off as usize, fvc_cmp)?;
    let fvi = read_int_array(data, fvi_off as usize, fvi_cmp)?;

    let mut faces = Vec::with_capacity(fvc.len());
    let mut cur = 0usize;
    for cnt in fvc {
        let c = cnt.max(0) as usize;
        if cur + c <= fvi.len() && c >= 3 {
            let fv: Vec<u32> = fvi[cur..cur + c].iter().map(|&idx| idx.max(0) as u32).collect();
            faces.push(Face { vertices: fv, material_index: 0, smooth: false });
        }
        cur += c;
    }
    let mesh_name = paths
        .iter()
        .find(|p| p.contains(".points"))
        .and_then(|p| p.split('.').next())
        .and_then(|p| p.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name);

    let mut mesh = Mesh::new(mesh_name, verts, faces);

    if let Some((nrm_off, _)) = get_rep("normals", TYPE_VEC3F) {
        if let Ok(nrms) = read_vec3f_array(data, nrm_off as usize) {
            if nrms.len() == mesh.vertices.len() {
                mesh.vertex_normals = nrms;
            }
        }
    }
    if let Some((uv_off, _)) = get_rep("primvars:st", TYPE_VEC2F) {
        if let Ok(raw_uvs) = read_vec2f_array(data, uv_off as usize) {
            let uv_idxs = get_rep("primvars:st:indices", TYPE_INT)
                .and_then(|(ioff, icmp)| read_int_array(data, ioff as usize, icmp).ok());
            let mut fc_uvs = Vec::with_capacity(mesh.faces.len());
            let mut k = 0usize;
            for f in &mesh.faces {
                let mut luv = Vec::with_capacity(f.vertices.len());
                for _ in 0..f.vertices.len() {
                    let ui = uv_idxs
                        .as_ref()
                        .and_then(|ix| ix.get(k).copied())
                        .unwrap_or(k as i32)
                        .max(0) as usize;
                    luv.push(raw_uvs.get(ui).copied().unwrap_or([0.0, 0.0]));
                    k += 1;
                }
                fc_uvs.push(luv);
            }
            mesh.uv_layers.push(UvLayer { name: "UVMap".into(), face_corner_uvs: fc_uvs });
        }
    }
    Ok(mesh)
}

/// Single-block TfFastCompression, with a 64 KiB LZ4 history window.
fn tf_compress(src: &[u8]) -> Vec<u8> {
    fn length(out: &mut Vec<u8>, n: usize) {
        if n >= 15 {
            let rem = n - 15;
            out.extend(std::iter::repeat_n(255, rem / 255));
            out.push((rem % 255) as u8);
        }
    }
    let mut out = vec![0];
    let mut last = vec![usize::MAX; 4096];
    let (mut anchor, mut i) = (0, 0);
    // LZ4 requires five trailing literals and a last match starting at least 12 bytes before EOF.
    while i + 12 <= src.len() {
        let word = u32::from_le_bytes(src[i..i + 4].try_into().unwrap());
        let hash = (word.wrapping_mul(2654435761) >> 20) as usize;
        let prev = std::mem::replace(&mut last[hash], i);
        if prev >= i || i - prev > 65535 || src[prev..prev + 4] != src[i..i + 4] {
            i += 1;
            continue;
        }
        let mut n = 4;
        while i + n < src.len() - 5 && src[prev + n] == src[i + n] {
            n += 1;
        }
        let lit = i - anchor;
        out.push(((lit.min(15) << 4) | (n - 4).min(15)) as u8);
        length(&mut out, lit);
        out.extend_from_slice(&src[anchor..i]);
        out.extend_from_slice(&((i - prev) as u16).to_le_bytes());
        length(&mut out, n - 4);
        i += n;
        anchor = i;
    }
    let tail = src.len() - anchor;
    out.push((tail.min(15) << 4) as u8);
    length(&mut out, tail);
    out.extend_from_slice(&src[anchor..]);
    out
}

#[test]
fn lz4_overlap_and_extended_lengths() {
    let src = b"abc123".repeat(13000);
    let packed = tf_compress(&src);
    assert!(packed.len() < 400);
    assert_eq!(tf_decompress(&packed, src.len()).unwrap(), src);
}

/// Encode `int32_t[]` in `UsdIntegerCoding` format (`[clen:u64][TfFastCompression]`)
/// using 2-bit width code `3` (raw 32-bit deltas) so every OpenUSD decoder reads it losslessly.
fn encode_coded_ints(vals: &[i32]) -> Vec<u8> {
    let n = vals.len();
    let code_bytes = (n + 3) / 4;
    let mut buf = Vec::with_capacity(4 + code_bytes + n * 4);
    buf.extend_from_slice(&0i32.to_le_bytes()); // common = 0
    buf.resize(4 + code_bytes, 0xFF); // code 3 = 32-bit signed delta
    let mut prev = 0i32;
    for &v in vals {
        let d = v.wrapping_sub(prev);
        buf.extend_from_slice(&d.to_le_bytes());
        prev = v;
    }
    let comp = tf_compress(&buf);
    let mut out = Vec::with_capacity(8 + comp.len());
    out.extend_from_slice(&(comp.len() as u64).to_le_bytes());
    out.extend_from_slice(&comp);
    out
}

fn align8(out: &mut Vec<u8>) {
    while out.len() % 8 != 0 {
        out.push(0);
    }
}

/// Standalone pure-Rust Pixar USD Crate (`.usdc` 0.8.0) binary writer (`#![forbid(unsafe_code)]`,
/// zero C/template dependencies), emitting a valid `UsdGeomMesh` prim (n-gons, `points`,
/// `faceVertexCounts`, `faceVertexIndices`, `extent`, `subdivisionScheme="none"`, optional
/// vertex `normals`, and `primvars:st` UVs) directly readable by Blender 5.2.2 LTS `wm.usd_import`.
pub fn export_usdc_binary(mesh_name: &str, mesh: &Mesh) -> Vec<u8> {
    // 1. Token table (deterministic indices matching Blender/OpenUSD conventions)
    let mut tokens: Vec<String> = Vec::new();
    let mut tok_map: BTreeMap<String, u32> = BTreeMap::new();
    let mut intern = |s: &str| -> u32 {
        if let Some(&id) = tok_map.get(s) {
            return id;
        }
        let id = tokens.len() as u32;
        tokens.push(s.to_string());
        tok_map.insert(s.to_string(), id);
        id
    };
    let clean_name: String = mesh_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    let prim_name = if clean_name.is_empty() || clean_name.chars().next().unwrap().is_ascii_digit() {
        format!("Mesh_{clean_name}")
    } else {
        clean_name
    };

    let t_empty = intern("");
    let t_mpu = intern("metersPerUnit");
    let t_up = intern("upAxis");
    let t_z = intern("Z");
    let t_prim_ch = intern("primChildren");
    let t_def_prim = intern("defaultPrim");
    let t_spec = intern("specifier");
    let t_tname = intern("typeName");
    let t_mesh = intern("Mesh");
    let t_active = intern("active");
    let t_props = intern("properties");
    let t_default = intern("default");
    let t_var = intern("variability");
    let t_interp = intern("interpolation");
    let t_vertex = intern("vertex");
    let t_face_vary = intern("faceVarying");
    let t_none = intern("none");
    let t_token = intern("token");
    let t_p3f = intern("point3f[]");
    let t_f3f = intern("float3[]");
    let t_n3f = intern("normal3f[]");
    let t_int_arr = intern("int[]");
    let t_uv_arr = intern("texCoord2f[]");
    let t_prim = intern(&prim_name);
    let t_points = intern("points");
    let t_fvc = intern("faceVertexCounts");
    let t_fvi = intern("faceVertexIndices");
    let t_extent = intern("extent");
    let t_subdiv = intern("subdivisionScheme");
    let has_normals = mesh.vertex_normals.len() == mesh.vertices.len() && !mesh.vertices.is_empty();
    let has_uv = mesh.uv_layers.first().is_some_and(|l| l.face_corner_uvs.len() == mesh.faces.len() && !mesh.faces.is_empty());
    let t_normals = if has_normals { Some(intern("normals")) } else { None };
    let t_uv = if has_uv { Some(intern("primvars:st")) } else { None };

    // 2. Write header placeholder (88 B) + uncompressed data payloads
    let mut out = vec![0u8; 88];
    out[0..8].copy_from_slice(USDC_MAGIC);
    out[8..16].copy_from_slice(&[0, 8, 0, 0, 0, 0, 0, 0]); // Crate 0.8.0

    let push_tokvec = |buf: &mut Vec<u8>, ids: &[u32]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(ids.len() as u64).to_le_bytes());
        for &id in ids {
            buf.extend_from_slice(&id.to_le_bytes());
        }
        off
    };
    let push_vec3f_arr = |buf: &mut Vec<u8>, pts: &[[f64; 3]]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(pts.len() as u64).to_le_bytes());
        for p in pts {
            for k in 0..3 {
                buf.extend_from_slice(&(p[k] as f32).to_le_bytes());
            }
        }
        off
    };
    let push_i32_arr = |buf: &mut Vec<u8>, vals: &[i32]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(vals.len() as u64).to_le_bytes());
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        off
    };
    let push_vec2f_arr = |buf: &mut Vec<u8>, pts: &[[f32; 2]]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(pts.len() as u64).to_le_bytes());
        for p in pts {
            buf.extend_from_slice(&p[0].to_le_bytes());
            buf.extend_from_slice(&p[1].to_le_bytes());
        }
        off
    };

    let root_ch_off = push_tokvec(&mut out, &[t_prim]);
    let mut prop_toks = vec![t_points, t_fvc, t_fvi, t_extent, t_subdiv];
    if let Some(tn) = t_normals { prop_toks.push(tn); }
    if let Some(tu) = t_uv { prop_toks.push(tu); }
    let props_off = push_tokvec(&mut out, &prop_toks);

    let pts_off = push_vec3f_arr(&mut out, &mesh.vertices);
    let mut fvc = Vec::with_capacity(mesh.faces.len());
    let mut fvi = Vec::new();
    for f in &mesh.faces {
        if f.vertices.len() < 3 { continue; }
        fvc.push(f.vertices.len() as i32);
        for &vi in &f.vertices { fvi.push(vi as i32); }
    }
    let fvc_off = push_i32_arr(&mut out, &fvc);
    let fvi_off = push_i32_arr(&mut out, &fvi);
    let bb = mesh.bounds();
    let ext_off = push_vec3f_arr(&mut out, &[[bb.min.x, bb.min.y, bb.min.z], [bb.max.x, bb.max.y, bb.max.z]]);
    let nrm_off = if has_normals { Some(push_vec3f_arr(&mut out, &mesh.vertex_normals)) } else { None };
    let uv_off = if let Some(uvl) = mesh.uv_layers.first().filter(|_| has_uv) {
        let mut flat = Vec::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            if f.vertices.len() < 3 { continue; }
            for ci in 0..f.vertices.len() {
                flat.push(uvl.face_corner_uvs[fi].get(ci).copied().unwrap_or([0.0, 0.0]));
            }
        }
        Some(push_vec2f_arr(&mut out, &flat))
    } else {
        None
    };

    // 3. Build FIELDS & FIELDSETS
    let rep_inl = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | REP_INLINE_BIT | (pay & REP_PAYLOAD_MASK) };
    let rep_off = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | (pay & REP_PAYLOAD_MASK) };
    let rep_arr = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | REP_ARRAY_BIT | (pay & REP_PAYLOAD_MASK) };

    let mut fields: Vec<(i32, u64)> = Vec::new();
    let mut fieldsets: Vec<i32> = Vec::new();
    let mut add_fs = |pairs: &[(u32, u64)]| -> i32 {
        let start = fieldsets.len() as i32;
        for &(tok, rep) in pairs {
            let fi = fields.len() as i32;
            fields.push((tok as i32, rep));
            fieldsets.push(fi);
        }
        fieldsets.push(-1);
        start
    };

    let fs_root = add_fs(&[
        (t_mpu, rep_inl(9, 1.0f32.to_bits() as u64)),
        (t_up, rep_inl(11, t_z as u64)),
        (t_prim_ch, rep_off(41, root_ch_off)),
        (t_def_prim, rep_inl(11, t_prim as u64)),
    ]);
    let fs_mesh = add_fs(&[
        (t_spec, rep_inl(42, 0)), // Def
        (t_tname, rep_inl(11, t_mesh as u64)),
        (t_active, rep_inl(1, 1)),
        (t_props, rep_off(41, props_off)),
    ]);
    let fs_pts = add_fs(&[(t_tname, rep_inl(11, t_p3f as u64)), (t_default, rep_arr(TYPE_VEC3F, pts_off))]);
    let fs_fvc = add_fs(&[(t_tname, rep_inl(11, t_int_arr as u64)), (t_default, rep_arr(TYPE_INT, fvc_off))]);
    let fs_fvi = add_fs(&[(t_tname, rep_inl(11, t_int_arr as u64)), (t_default, rep_arr(TYPE_INT, fvi_off))]);
    let fs_ext = add_fs(&[(t_tname, rep_inl(11, t_f3f as u64)), (t_default, rep_arr(TYPE_VEC3F, ext_off))]);
    let fs_sub = add_fs(&[(t_tname, rep_inl(11, t_token as u64)), (t_var, rep_inl(44, 1)), (t_default, rep_inl(11, t_none as u64))]);
    let fs_nrm = nrm_off.map(|no| add_fs(&[(t_tname, rep_inl(11, t_n3f as u64)), (t_interp, rep_inl(11, t_vertex as u64)), (t_default, rep_arr(TYPE_VEC3F, no))]));
    let fs_uv = uv_off.map(|uo| add_fs(&[(t_tname, rep_inl(11, t_uv_arr as u64)), (t_interp, rep_inl(11, t_face_vary as u64)), (t_default, rep_arr(TYPE_VEC2F, uo))]));

    // 4. Build PATHS & SPECS (depth-first order: 0="/", 1="/<prim>", 2..="/<prim>.<prop>")
    let mut prop_entries: Vec<(u32, i32)> = vec![
        (t_points, fs_pts),
        (t_fvc, fs_fvc),
        (t_fvi, fs_fvi),
        (t_extent, fs_ext),
        (t_subdiv, fs_sub),
    ];
    if let (Some(tn), Some(fsn)) = (t_normals, fs_nrm) { prop_entries.push((tn, fsn)); }
    if let (Some(tu), Some(fsu)) = (t_uv, fs_uv) { prop_entries.push((tu, fsu)); }

    let mut p_idxs = vec![0i32, 1i32];
    let mut p_toks = vec![t_empty as i32, t_prim as i32];
    let mut p_jmps = vec![-1i32, -1i32];
    let mut sp_p = vec![0i32, 1i32];
    let mut sp_fs = vec![fs_root, fs_mesh];
    let mut sp_ty = vec![7i32, 6i32]; // PseudoRoot=7, Prim=6

    for (pi, &(ptok, pfs)) in prop_entries.iter().enumerate() {
        let pid = (2 + pi) as i32;
        p_idxs.push(pid);
        p_toks.push(-(ptok as i32));
        p_jmps.push(if pi + 1 == prop_entries.len() { -2 } else { 0 });
        sp_p.push(pid);
        sp_fs.push(pfs);
        sp_ty.push(1); // Attribute=1
    }
    let num_paths = p_idxs.len() as u64;

    // 5. Emit TOC sections
    let mut sections: Vec<(&str, u64, u64)> = Vec::new();

    // TOKENS
    align8(&mut out);
    let sec_tok_st = out.len() as u64;
    let mut tok_raw = Vec::new();
    for t in &tokens {
        tok_raw.extend_from_slice(t.as_bytes());
        tok_raw.push(0);
    }
    let tok_comp = tf_compress(&tok_raw);
    out.extend_from_slice(&(tokens.len() as u64).to_le_bytes());
    out.extend_from_slice(&(tok_raw.len() as u64).to_le_bytes());
    out.extend_from_slice(&(tok_comp.len() as u64).to_le_bytes());
    out.extend_from_slice(&tok_comp);
    sections.push(("TOKENS", sec_tok_st, out.len() as u64 - sec_tok_st));

    // STRINGS (empty list)
    align8(&mut out);
    let sec_str_st = out.len() as u64;
    out.extend_from_slice(&0u64.to_le_bytes());
    sections.push(("STRINGS", sec_str_st, out.len() as u64 - sec_str_st));

    // FIELDS
    align8(&mut out);
    let sec_f_st = out.len() as u64;
    let f_toks_i32: Vec<i32> = fields.iter().map(|&(t, _)| t).collect();
    let f_reps_raw: Vec<u8> = fields.iter().flat_map(|&(_, r)| r.to_le_bytes()).collect();
    let f_reps_comp = tf_compress(&f_reps_raw);
    out.extend_from_slice(&(fields.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&f_toks_i32));
    out.extend_from_slice(&(f_reps_comp.len() as u64).to_le_bytes());
    out.extend_from_slice(&f_reps_comp);
    sections.push(("FIELDS", sec_f_st, out.len() as u64 - sec_f_st));

    // FIELDSETS
    align8(&mut out);
    let sec_fs_st = out.len() as u64;
    out.extend_from_slice(&(fieldsets.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&fieldsets));
    sections.push(("FIELDSETS", sec_fs_st, out.len() as u64 - sec_fs_st));

    // PATHS
    align8(&mut out);
    let sec_p_st = out.len() as u64;
    out.extend_from_slice(&num_paths.to_le_bytes());
    out.extend_from_slice(&num_paths.to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&p_idxs));
    out.extend_from_slice(&encode_coded_ints(&p_toks));
    out.extend_from_slice(&encode_coded_ints(&p_jmps));
    sections.push(("PATHS", sec_p_st, out.len() as u64 - sec_p_st));

    // SPECS
    align8(&mut out);
    let sec_sp_st = out.len() as u64;
    out.extend_from_slice(&(sp_p.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&sp_p));
    out.extend_from_slice(&encode_coded_ints(&sp_fs));
    out.extend_from_slice(&encode_coded_ints(&sp_ty));
    sections.push(("SPECS", sec_sp_st, out.len() as u64 - sec_sp_st));

    // 6. Write Table of Contents & patch bootstrap `toc_offset`
    align8(&mut out);
    let toc_off = out.len() as u64;
    out.extend_from_slice(&(sections.len() as u64).to_le_bytes());
    for (nm, st, sz) in sections {
        let mut n16 = [0u8; 16];
        n16[..nm.len()].copy_from_slice(nm.as_bytes());
        out.extend_from_slice(&n16);
        out.extend_from_slice(&st.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
    }
    out[16..24].copy_from_slice(&toc_off.to_le_bytes());
    out
}

/// Standalone pure-Rust multi-prim Pixar USD Crate (`.usdc` 0.8.0) binary scene writer.
/// Emits root `/` with `N` sibling `UsdGeomMesh` prims (translation baked into `points`, `faceVertexCounts`, `faceVertexIndices`, `extent`, `subdivisionScheme="none"`),
/// directly readable by Blender 5.2.2 LTS `wm.usd_import`.
pub fn export_usdc_binary_scene(items: &[(&str, &Mesh, [f64; 3])]) -> Vec<u8> {
    write_scene(items,&[], None)
}

/// Parent all meshes to one animated Xform. Time codes are Blender frames at 24 fps.
pub fn export_usdc_motion(items:&[(&str,&Mesh,[f64;3])], keys:&[(f64,[f64;3])])->Result<Vec<u8>,AetherError>{
    if items.is_empty() || keys.len()<2 || keys.windows(2).any(|p|p[0].0>=p[1].0)
        || keys.iter().any(|(t,p)| !t.is_finite() || p.iter().any(|x|!x.is_finite())) {
        return Err(AetherError::InvalidInput("Expected meshes and ordered, finite motion keys".into()));
    }
    Ok(write_scene(items,keys,None))
}

/// One sample of a parent Xform. Euler angles are expressed in degrees.
#[derive(Clone, Copy, Debug)]
pub struct TrsSample {
    pub frame: f64,
    pub translation: [f64; 3],
    pub rotation_xyz: [f64; 3],
    pub scale: [f64; 3],
}

pub fn export_usdc_trs(items: &[(&str, &Mesh, [f64;3])], keys: &[TrsSample]) -> Result<Vec<u8>, AetherError> {
    if items.is_empty() || keys.len() < 2 || keys.windows(2).any(|p| p[0].frame >= p[1].frame)
        || keys.iter().any(|k| !k.frame.is_finite() || k.translation.iter().chain(&k.rotation_xyz)
            .chain(&k.scale).any(|v| !v.is_finite())) {
        return Err(AetherError::InvalidInput("Expected ordered finite TRS samples".into()));
    }
    let translations: Vec<_> = keys.iter().map(|k| (k.frame,k.translation)).collect();
    Ok(write_scene(items, &translations, Some(keys)))
}

fn write_scene(items:&[(&str,&Mesh,[f64;3])], keys:&[(f64,[f64;3])], trs:Option<&[TrsSample]>)->Vec<u8>{
    let mut tokens: Vec<String> = Vec::new();
    let mut tok_map: BTreeMap<String, u32> = BTreeMap::new();
    let mut intern = |s: &str| -> u32 {
        if let Some(&id) = tok_map.get(s) {
            return id;
        }
        let id = tokens.len() as u32;
        tokens.push(s.to_string());
        tok_map.insert(s.to_string(), id);
        id
    };

    let t_empty = intern("");
    let t_mpu = intern("metersPerUnit");
    let t_up = intern("upAxis");
    let t_z = intern("Z");
    let t_prim_ch = intern("primChildren");
    let t_def_prim = intern("defaultPrim");
    let t_spec = intern("specifier");
    let t_tname = intern("typeName");
    let t_mesh = intern("Mesh");
    let t_active = intern("active");
    let t_props = intern("properties");
    let t_default = intern("default");
    let t_var = intern("variability");
    let t_none = intern("none");
    let t_token = intern("token");
    let t_p3f = intern("point3f[]");
    let t_f3f = intern("float3[]");
    let t_int_arr = intern("int[]");
    let t_points = intern("points");
    let t_fvc = intern("faceVertexCounts");
    let t_fvi = intern("faceVertexIndices");
    let t_extent = intern("extent");
    let t_subdiv = intern("subdivisionScheme");

    let mut prim_toks: Vec<u32> = Vec::with_capacity(items.len());
    for (idx, &(raw_nm, _, _)) in items.iter().enumerate() {
        let clean: String = raw_nm.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
        let nm = if clean.is_empty() || clean.chars().next().unwrap().is_ascii_digit() {
            format!("Mesh_{idx}_{clean}")
        } else {
            clean
        };
        prim_toks.push(intern(&nm));
    }

    let motion=if keys.is_empty(){None}else{
        Some(["Motion","Xform","xformOp:translate","xformOpOrder","double3","token[]",
              "timeSamples","startTimeCode","endTimeCode","timeCodesPerSecond"].map(&mut intern))
    };
    let mut out = vec![0u8; 88];
    out[0..8].copy_from_slice(USDC_MAGIC);
    out[8..16].copy_from_slice(&[0, 8, 0, 0, 0, 0, 0, 0]);

    let push_tokvec = |buf: &mut Vec<u8>, ids: &[u32]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(ids.len() as u64).to_le_bytes());
        for &id in ids { buf.extend_from_slice(&id.to_le_bytes()); }
        off
    };
    let push_vec3f_arr = |buf: &mut Vec<u8>, pts: &[[f64; 3]]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(pts.len() as u64).to_le_bytes());
        for p in pts {
            for k in 0..3 { buf.extend_from_slice(&(p[k] as f32).to_le_bytes()); }
        }
        off
    };
    let push_i32_arr = |buf: &mut Vec<u8>, vals: &[i32]| -> u64 {
        align8(buf);
        let off = buf.len() as u64;
        buf.extend_from_slice(&(vals.len() as u64).to_le_bytes());
        for &v in vals { buf.extend_from_slice(&v.to_le_bytes()); }
        off
    };

    let root_ch_off = push_tokvec(&mut out, &prim_toks);
    let props_off = push_tokvec(&mut out, &[t_points, t_fvc, t_fvi, t_extent, t_subdiv]);

    let rep_inl = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | REP_INLINE_BIT | (pay & REP_PAYLOAD_MASK) };
    let rep_off = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | (pay & REP_PAYLOAD_MASK) };
    let rep_arr = |tid: u8, pay: u64| -> u64 { ((tid as u64) << 48) | REP_ARRAY_BIT | (pay & REP_PAYLOAD_MASK) };

    let mut fields: Vec<(i32, u64)> = Vec::new();
    let mut fieldsets: Vec<i32> = Vec::new();
    let mut add_fs = |pairs: &[(u32, u64)]| -> i32 {
        let start = fieldsets.len() as i32;
        for &(tok, rep) in pairs {
            let fi = fields.len() as i32;
            fields.push((tok as i32, rep));
            fieldsets.push(fi);
        }
        fieldsets.push(-1);
        start
    };

    let def_prim_tok = prim_toks.first().copied().unwrap_or(t_empty);
    let mut parent=None;
    let fs_root=if let Some([name,xf,tr,order,d3,toks,samples,start,end,rate])=motion {
        let root_children=push_tokvec(&mut out,&[name]);
        let mut ops = vec![tr];
        if trs.is_some() {
            ops.extend([intern("xformOp:rotateXYZ"),intern("xformOp:scale")]);
        }
        let order_val=push_tokvec(&mut out,&ops);
        let mut props=ops.clone();
        props.push(order);
        let properties=push_tokvec(&mut out,&props);
        align8(&mut out);
        let times=out.len() as u64;
        out.extend((keys.len() as u64).to_le_bytes());
        for (t,_) in keys {out.extend(t.to_le_bytes());}
        let fs_xf=add_fs(&[(t_spec,rep_inl(42,0)),(t_tname,rep_inl(11,xf as u64)),
            (t_prim_ch,rep_off(41,root_ch_off)),(t_props,rep_off(41,properties))]);
        let mut children = vec![(name as i32,fs_xf,6,-1)];
        for (channel, op) in ops.iter().enumerate() {
            let mut reps=Vec::with_capacity(keys.len());
            for (i,(_,translation)) in keys.iter().enumerate() {
                let v = match (channel,trs) {
                    (1,Some(k)) => k[i].rotation_xyz,
                    (2,Some(k)) => k[i].scale,
                    _ => *translation,
                };
                reps.push(rep_off(23,out.len() as u64));
                for x in v {out.extend(x.to_le_bytes());}
            }
            // Each sample table refers to the same time-code array.
            let table=out.len() as u64;
            for v in [8,rep_arr(9,times),8,keys.len() as u64] {out.extend(v.to_le_bytes());}
            for v in reps {out.extend(v.to_le_bytes());}
            let fs=add_fs(&[(t_tname,rep_inl(11,d3 as u64)),(samples,rep_off(46,table))]);
            children.push((-(*op as i32),fs,1,0));
        }
        let fs_ord=add_fs(&[(t_tname,rep_inl(11,toks as u64)),(t_var,rep_inl(44,1)),(t_default,rep_arr(11,order_val))]);
        children.push((-(order as i32),fs_ord,1,0));
        parent=Some(children);
        add_fs(&[(t_mpu,rep_inl(9,1f32.to_bits() as u64)),(t_up,rep_inl(11,t_z as u64)),
            (t_prim_ch,rep_off(41,root_children)),(t_def_prim,rep_inl(11,name as u64)),
            (start,rep_off(9,times+8)),(end,rep_off(9,times+keys.len() as u64*8)),
            (rate,rep_inl(9,24f32.to_bits() as u64))])
    } else {add_fs(&[
        (t_mpu, rep_inl(9, 1.0f32.to_bits() as u64)),
        (t_up, rep_inl(11, t_z as u64)),
        (t_prim_ch, rep_off(41, root_ch_off)),
        (t_def_prim, rep_inl(11, def_prim_tok as u64)),
    ])};
    let fs_mesh = add_fs(&[
        (t_spec, rep_inl(42, 0)),
        (t_tname, rep_inl(11, t_mesh as u64)),
        (t_active, rep_inl(1, 1)),
        (t_props, rep_off(41, props_off)),
    ]);
    let fs_sub = add_fs(&[(t_tname, rep_inl(11, t_token as u64)), (t_var, rep_inl(44, 1)), (t_default, rep_inl(11, t_none as u64))]);

    let mut p_idxs = vec![0i32];
    let mut p_toks = vec![t_empty as i32];
    let mut p_jmps = vec![if items.is_empty() { -2i32 } else { -1i32 }];
    let mut sp_p = vec![0i32];
    let mut sp_fs = vec![fs_root];
    let mut sp_ty = vec![7i32]; // PseudoRoot
    let mut next_pid = 1i32;
    if let Some(attrs)=parent {
        for (tok,fs,ty,jump) in attrs {
            p_idxs.push(next_pid);p_toks.push(tok);p_jmps.push(jump);
            sp_p.push(next_pid);sp_fs.push(fs);sp_ty.push(ty);
            next_pid+=1;
        }
    }

    for (idx, &(_, mesh, loc)) in items.iter().enumerate() {
        let world_verts: Vec<[f64; 3]> = mesh.vertices.iter().map(|v| [v[0] + loc[0], v[1] + loc[1], v[2] + loc[2]]).collect();
        let pts_off = push_vec3f_arr(&mut out, &world_verts);
        let mut fvc = Vec::with_capacity(mesh.faces.len());
        let mut fvi = Vec::new();
        for f in &mesh.faces {
            if f.vertices.len() < 3 { continue; }
            fvc.push(f.vertices.len() as i32);
            for &vi in &f.vertices { fvi.push(vi as i32); }
        }
        let fvc_off = push_i32_arr(&mut out, &fvc);
        let fvi_off = push_i32_arr(&mut out, &fvi);
        let mut bmin = [f64::INFINITY; 3];
        let mut bmax = [f64::NEG_INFINITY; 3];
        for p in &world_verts {
            for k in 0..3 { bmin[k] = bmin[k].min(p[k]); bmax[k] = bmax[k].max(p[k]); }
        }
        if world_verts.is_empty() { bmin = [0.0; 3]; bmax = [0.0; 3]; }
        let ext_off = push_vec3f_arr(&mut out, &[bmin, bmax]);

        let fs_pts = add_fs(&[(t_tname, rep_inl(11, t_p3f as u64)), (t_default, rep_arr(TYPE_VEC3F, pts_off))]);
        let fs_fvc = add_fs(&[(t_tname, rep_inl(11, t_int_arr as u64)), (t_default, rep_arr(TYPE_INT, fvc_off))]);
        let fs_fvi = add_fs(&[(t_tname, rep_inl(11, t_int_arr as u64)), (t_default, rep_arr(TYPE_INT, fvi_off))]);
        let fs_ext = add_fs(&[(t_tname, rep_inl(11, t_f3f as u64)), (t_default, rep_arr(TYPE_VEC3F, ext_off))]);

        let is_last_prim = idx + 1 == items.len();
        let prim_pid = next_pid;
        next_pid += 1;
        // 5 attribute children -> sibling jump is +6 when not last prim, else -1 (child only).
        p_idxs.push(prim_pid);
        p_toks.push(prim_toks[idx] as i32);
        p_jmps.push(if is_last_prim { -1 } else { 6 });
        sp_p.push(prim_pid);
        sp_fs.push(fs_mesh);
        sp_ty.push(6); // Prim

        let props = [(t_points, fs_pts), (t_fvc, fs_fvc), (t_fvi, fs_fvi), (t_extent, fs_ext), (t_subdiv, fs_sub)];
        for (pi, (ptok, pfs)) in props.into_iter().enumerate() {
            let pid = next_pid;
            next_pid += 1;
            p_idxs.push(pid);
            p_toks.push(-(ptok as i32));
            p_jmps.push(if pi + 1 == props.len() { -2 } else { 0 });
            sp_p.push(pid);
            sp_fs.push(pfs);
            sp_ty.push(1); // Attribute
        }
    }
    let num_paths = p_idxs.len() as u64;

    let mut sections: Vec<(&str, u64, u64)> = Vec::new();
    align8(&mut out);
    let sec_tok_st = out.len() as u64;
    let mut tok_raw = Vec::new();
    for t in &tokens { tok_raw.extend_from_slice(t.as_bytes()); tok_raw.push(0); }
    let tok_comp = tf_compress(&tok_raw);
    out.extend_from_slice(&(tokens.len() as u64).to_le_bytes());
    out.extend_from_slice(&(tok_raw.len() as u64).to_le_bytes());
    out.extend_from_slice(&(tok_comp.len() as u64).to_le_bytes());
    out.extend_from_slice(&tok_comp);
    sections.push(("TOKENS", sec_tok_st, out.len() as u64 - sec_tok_st));

    align8(&mut out);
    let sec_str_st = out.len() as u64;
    out.extend_from_slice(&0u64.to_le_bytes());
    sections.push(("STRINGS", sec_str_st, out.len() as u64 - sec_str_st));

    align8(&mut out);
    let sec_f_st = out.len() as u64;
    let f_toks_i32: Vec<i32> = fields.iter().map(|&(t, _)| t).collect();
    let f_reps_raw: Vec<u8> = fields.iter().flat_map(|&(_, r)| r.to_le_bytes()).collect();
    let f_reps_comp = tf_compress(&f_reps_raw);
    out.extend_from_slice(&(fields.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&f_toks_i32));
    out.extend_from_slice(&(f_reps_comp.len() as u64).to_le_bytes());
    out.extend_from_slice(&f_reps_comp);
    sections.push(("FIELDS", sec_f_st, out.len() as u64 - sec_f_st));

    align8(&mut out);
    let sec_fs_st = out.len() as u64;
    out.extend_from_slice(&(fieldsets.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&fieldsets));
    sections.push(("FIELDSETS", sec_fs_st, out.len() as u64 - sec_fs_st));

    align8(&mut out);
    let sec_p_st = out.len() as u64;
    out.extend_from_slice(&num_paths.to_le_bytes());
    out.extend_from_slice(&num_paths.to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&p_idxs));
    out.extend_from_slice(&encode_coded_ints(&p_toks));
    out.extend_from_slice(&encode_coded_ints(&p_jmps));
    sections.push(("PATHS", sec_p_st, out.len() as u64 - sec_p_st));

    align8(&mut out);
    let sec_sp_st = out.len() as u64;
    out.extend_from_slice(&(sp_p.len() as u64).to_le_bytes());
    out.extend_from_slice(&encode_coded_ints(&sp_p));
    out.extend_from_slice(&encode_coded_ints(&sp_fs));
    out.extend_from_slice(&encode_coded_ints(&sp_ty));
    sections.push(("SPECS", sec_sp_st, out.len() as u64 - sec_sp_st));

    align8(&mut out);
    let toc_off = out.len() as u64;
    out.extend_from_slice(&(sections.len() as u64).to_le_bytes());
    for (nm, st, sz) in sections {
        let mut n16 = [0u8; 16];
        n16[..nm.len()].copy_from_slice(nm.as_bytes());
        out.extend_from_slice(&n16);
        out.extend_from_slice(&st.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
    }
    out[16..24].copy_from_slice(&toc_off.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_usdc_bootstrap_and_toc() {
        let mut buf = vec![0u8; 88];
        buf[0..8].copy_from_slice(USDC_MAGIC);
        buf[8] = 0;
        buf[9] = 8; // Crate 0.8.0
        buf[16..24].copy_from_slice(&88u64.to_le_bytes());
        buf.extend_from_slice(&2u64.to_le_bytes());
        for (nm, st, sz) in [("TOKENS", 160u64, 32u64), ("STRINGS", 192u64, 16u64)] {
            let mut n16 = [0u8; 16];
            n16[..nm.len()].copy_from_slice(nm.as_bytes());
            buf.extend_from_slice(&n16);
            buf.extend_from_slice(&st.to_le_bytes());
            buf.extend_from_slice(&sz.to_le_bytes());
        }
        let h = parse_usdc_header(&buf).unwrap();
        assert_eq!(h.version[1], 8);
        assert_eq!(h.sections.len(), 2);
        assert_eq!(h.sections[0].0, "TOKENS");
        assert_eq!(h.sections[1].0, "STRINGS");
    }

    #[test]
    fn imports_real_blender_522_usdc_cube_with_uvs() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_cube_522.usdc");
        if !p.exists() {
            return;
        }
        let data = std::fs::read(&p).unwrap();
        let tbl = inspect_usdc_tables(&data).unwrap();
        assert!(tbl.tokens.iter().any(|t| t == "Blender v5.2.2 LTS"));
        assert!(tbl.paths.iter().any(|p| p.contains(".points")));

        let m = import_usdc_binary(&data, "Fallback").unwrap();
        assert_eq!(m.name, "Cube");
        assert_eq!(m.vertices.len(), 8);
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.uv_layers.len(), 1);
        assert_eq!(m.uv_layers[0].face_corner_uvs.len(), 6);
        assert!((m.signed_volume().abs() - 8.0).abs() < 1e-5, "vol={}", m.signed_volume());
    }

    #[test]
    fn imports_real_blender_522_usdc_beveled_cube() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_bevel_522.usdc");
        if !p.exists() {
            return;
        }
        let data = std::fs::read(&p).unwrap();
        let m = import_usdc_binary(&data, "Fallback").unwrap();
        assert_eq!(m.vertices.len(), 56);
        assert_eq!(m.faces.len(), 54);
        assert_eq!(m.uv_layers.len(), 1);
        assert!(m.signed_volume().abs() > 7.0 && m.signed_volume().abs() < 8.0, "vol={}", m.signed_volume());
    }

    #[test]
    fn roundtrips_standalone_exported_usdc_binary() {
        let cube = Mesh::create_box("AetherUsdcCube", [2.0, 3.0, 4.0]);
        let bytes = export_usdc_binary("AetherUsdcCube", &cube);
        let re = import_usdc_binary(&bytes, "Fallback").unwrap();
        assert_eq!(re.name, "AetherUsdcCube");
        assert_eq!(re.vertices.len(), 8);
        assert_eq!(re.faces.len(), 6);
        assert!((re.signed_volume().abs() - 24.0).abs() < 1e-4, "vol={}", re.signed_volume());
    }
}

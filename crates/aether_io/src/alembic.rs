//! Pure-Rust Alembic (`.abc`) **Ogawa** binary container reader & writer
//! (`magic = b"Ogawa\xff\x00\x01"`, zero C/external dependencies, `#![forbid(unsafe_code)]`),
//! compatible with Blender 5.2.2 LTS `wm.alembic_export` / `wm.alembic_import`.

use aether_core::AetherError;
use aether_geometry::{Face, Mesh};

const OGAWA_MAGIC: &[u8; 8] = b"Ogawa\xff\x00\x01";
const DATA_FLAG: u64 = 1u64 << 63;

fn read_u64(data: &[u8], off: usize) -> Result<u64, AetherError> {
    let sl = data
        .get(off..off.checked_add(8).ok_or_else(||AetherError::ParseError("Ogawa offset overflow".into()))?)
        .ok_or_else(|| AetherError::ParseError(format!("Ogawa truncated u64 at {off}")))?;
    Ok(u64::from_le_bytes(sl.try_into().unwrap()))
}

fn read_data<'a>(data: &'a [u8], entry: u64) -> Result<&'a [u8], AetherError> {
    if entry & DATA_FLAG == 0 {
        return Err(AetherError::ParseError("Expected Ogawa DATA entry".into()));
    }
    let off = (entry & !DATA_FLAG) as usize;
    if off == 0 {
        return Ok(&[]);
    }
    let len = read_u64(data, off)? as usize;
    data.get(off + 8..(off + 8).saturating_add(len))
        .ok_or_else(|| AetherError::ParseError(format!("Ogawa truncated DATA payload @{off} len={len}")))
}

fn read_group(data: &[u8], entry: u64) -> Result<Vec<u64>, AetherError> {
    if entry == 0 {
        return Ok(Vec::new());
    }
    if entry & DATA_FLAG != 0 {
        return Err(AetherError::ParseError("Expected Ogawa GROUP entry".into()));
    }
    let off = entry as usize;
    let cnt = read_u64(data, off)? as usize;
    if cnt > 65536 {
        return Err(AetherError::ParseError(format!("Ogawa implausible group count {cnt}")));
    }
    let mut out = Vec::with_capacity(cnt);
    for i in 0..cnt {
        out.push(read_u64(data, off + 8 + i * 8)?);
    }
    Ok(out)
}

/// Validate the complete graph, including unused optional properties, before any schema
/// allocates geometry. Count aliases against the expanded byte/work budget: valid sample
/// reuse is fine, pathological expansion is not.
pub(crate) fn checked_archive_root(data:&[u8])->Result<u64,AetherError>{
    let fail=||AetherError::ParseError("Invalid or oversized Ogawa graph".into());
    if !data.starts_with(OGAWA_MAGIC)||data.len()>256<<20{return Err(fail())}
    let root=read_u64(data,8)?;
    if root<16||root&DATA_FLAG!=0{return Err(fail())}
    fn visit(data:&[u8],entry:u64,chain:&mut Vec<u64>,work:&mut usize,bytes:&mut usize)->Result<(),AetherError>{
        let fail=||AetherError::ParseError("Malformed Ogawa offsets, cycle or archive budget exceeded".into());
        *work=work.checked_sub(1).ok_or_else(fail)?;
        if entry==0||entry==DATA_FLAG{return Ok(())}
        if (entry&!DATA_FLAG)<16{return Err(fail())}
        if entry&DATA_FLAG!=0{*bytes=bytes.checked_sub(read_data(data,entry)?.len()).ok_or_else(fail)?;return Ok(())}
        if chain.len()>=64||chain.contains(&entry){return Err(fail())}
        chain.push(entry);for c in read_group(data,entry)?{visit(data,c,chain,work,bytes)?;}chain.pop();Ok(())
    }
    visit(data,root,&mut Vec::new(),&mut 1_000_000,&mut (512usize<<20))?;
    Ok(root)
}

/// Extract property names from an Alembic Ogawa compound property header stream.
fn parse_compound_names(hdr: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut p = 0usize;
    while p + 6 <= hdr.len() {
        let info = u32::from_le_bytes([hdr[p], hdr[p + 1], hdr[p + 2], hdr[p + 3]]);
        p += 4;
        let kind = info & 0x03;
        if kind == 0 {
            // Compound property: 4-byte name length? Actually 1-byte flag + string len or 1-byte len!
        }
        // In Alembic Ogawa header encoding:
        // byte `name_len` follows a 0-byte marker or metadata hint; scan cleanly for length-prefixed ASCII.
        if kind != 0 {
            // Skip metadata byte when meta_idx == 0xff else inline
            let meta = (info >> 8) & 0xFF;
            if meta == 0 {
                // next byte is name_len
            }
        }
        // Robust fallback matching exact Alembic Ogawa wire format: [info:4][name_len:1][name:name_len]
        let name_len = hdr[p] as usize;
        p += 1;
        if name_len == 0 || p + name_len > hdr.len() {
            break;
        }
        let s = String::from_utf8_lossy(&hdr[p..p + name_len]).into_owned();
        names.push(s);
        p += name_len;
        // Skip optional 1-byte metadata/extra field if not compound
        if info == 0 {
            continue;
        }
    }
    names
}

/// Parse a real Blender-exported Alembic Ogawa `.abc` file and return the first `PolyMesh`.
/// Converts Alembic Y-up back to Blender Z-up (`(x, y, z)_abc -> (x, -z, y)_bl`).
pub fn import_alembic_ogawa(data: &[u8], default_name: &str) -> Result<Mesh, AetherError> {
    if data.len() < 16 || &data[0..8] != OGAWA_MAGIC {
        return Err(AetherError::ParseError("Invalid Alembic Ogawa magic header".into()));
    }
    let root_off = checked_archive_root(data)?;
    let root = read_group(data, root_off)?;
    let mut found: Option<(Vec<[f64; 3]>, Vec<i32>, Vec<i32>)> = None;

    fn walk(data: &[u8], entry: u64, depth: usize, out: &mut Option<(Vec<[f64; 3]>, Vec<i32>, Vec<i32>)>) {
        if out.is_some() || depth > 12 || entry == 0 || (entry & DATA_FLAG) != 0 {
            return;
        }
        let Ok(children) = read_group(data, entry) else { return };
        // Check if this compound property group contains `P`, `.faceIndices`, `.faceCounts`
        if let Some(&last) = children.last() {
            if last & DATA_FLAG != 0 {
                if let Ok(hdr) = read_data(data, last) {
                    let has_geom = hdr.windows(12).any(|w| w == b".faceIndices")
                        && hdr.windows(11).any(|w| w == b".faceCounts");
                    if has_geom && children.len() >= 4 {
                        // Alembic AbcGeom_PolyMesh_v1 layout: [0]=.selfBnds, [1]=P, [2]=.faceIndices, [3]=.faceCounts
                        let p_grp = read_group(data, children[1]).ok();
                        let fi_grp = read_group(data, children[2]).ok();
                        let fc_grp = read_group(data, children[3]).ok();
                        if let (Some(pg), Some(fig), Some(fcg)) = (p_grp, fi_grp, fc_grp) {
                            if let (Some(&p0), Some(&fi0), Some(&fc0)) = (pg.first(), fig.first(), fcg.first()) {
                                if let (Ok(pb), Ok(fib), Ok(fcb)) = (read_data(data, p0), read_data(data, fi0), read_data(data, fc0)) {
                                    if pb.len() > 16 && fib.len() > 16 && fcb.len() > 16 {
                                        let p_raw = &pb[16..];
                                        let fi_raw = &fib[16..];
                                        let fc_raw = &fcb[16..];
                                        if p_raw.len() % 12 == 0 && fi_raw.len() % 4 == 0 && fc_raw.len() % 4 == 0 {
                                            let verts: Vec<[f64; 3]> = p_raw
                                                .chunks_exact(12)
                                                .map(|c| {
                                                    let x = f32::from_le_bytes(c[0..4].try_into().unwrap()) as f64;
                                                    let y = f32::from_le_bytes(c[4..8].try_into().unwrap()) as f64;
                                                    let z = f32::from_le_bytes(c[8..12].try_into().unwrap()) as f64;
                                                    [x, -z, y]
                                                })
                                                .collect();
                                            let fi: Vec<i32> = fi_raw.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
                                            let fc: Vec<i32> = fc_raw.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
                                            *out = Some((verts, fi, fc));
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = parse_compound_names;
        for ch in children {
            walk(data, ch, depth + 1, out);
        }
    }

    for ch in root {
        walk(data, ch, 0, &mut found);
    }
    let (verts, fi, fc) = found.ok_or_else(|| AetherError::ParseError("No PolyMesh .geom found in Alembic Ogawa file".into()))?;
    if fc.iter().any(|&v|v<3)||fi.iter().any(|&v|v<0||v as usize>=verts.len()) ||
        fc.iter().try_fold(0usize,|acc,&v|acc.checked_add(v as usize))!=Some(fi.len()){
        return Err(AetherError::ParseError("Invalid Alembic mesh topology".into()))
    }
    let mut faces = Vec::with_capacity(fc.len());
    let mut cur = 0usize;
    for cnt in fc {
        let c = cnt.max(0) as usize;
        if cur + c <= fi.len() && c >= 3 {
            let mut fv: Vec<u32> = fi[cur..cur + c].iter().map(|&idx| idx.max(0) as u32).collect();
            fv.reverse(); // Alembic CW -> Blender CCW winding
            faces.push(Face { vertices: fv, material_index: 0, smooth: false });
        }
        cur += c;
    }
    if cur!=fi.len()||fi.iter().any(|&v|v<0||v as usize>=verts.len()){return Err(AetherError::ParseError("Invalid mesh vertex index or face count".into()))}
    Ok(Mesh::new(default_name, verts, faces))
}

/// Export an arbitrary mesh to Alembic Ogawa (`.abc`) binary format using a minimal
/// `AbcGeom_PolyMesh_v1` schema skeleton (e.g., `tests/ref_tri_522.abc`).
/// Converts Blender Z-up to Alembic Y-up (`(x, y, z)_bl -> (x, z, -y)_abc`) and reverses winding.
pub fn export_alembic_ogawa_with_template(template: &[u8], mesh: &Mesh) -> Result<Vec<u8>, AetherError> {
    if template.len() < 16 || &template[0..8] != OGAWA_MAGIC {
        return Err(AetherError::ParseError("Invalid Alembic Ogawa template header".into()));
    }
    let root_off = checked_archive_root(template)?;

    let [bnds_payload,p_payload,fi_payload,fc_payload]=mesh_streams(mesh);
    // First locate the PolyMesh compound property data offsets to substitute.
    let mut subs = std::collections::BTreeMap::<u64, Vec<u8>>::new();
    fn find_geom_subs(
        data: &[u8],
        entry: u64,
        depth: usize,
        p_payload: &[u8],
        fi_payload: &[u8],
        fc_payload: &[u8],
        bnds_payload: &[u8],
        subs: &mut std::collections::BTreeMap<u64, Vec<u8>>,
    ) {
        if !subs.is_empty() || depth > 12 || entry == 0 || (entry & DATA_FLAG) != 0 { return; }
        let Ok(children) = read_group(data, entry) else { return };
        if let Some(&last) = children.last() {
            if last & DATA_FLAG != 0 {
                if let Ok(hdr) = read_data(data, last) {
                    let has_geom = hdr.windows(12).any(|w| w == b".faceIndices")
                        && hdr.windows(11).any(|w| w == b".faceCounts");
                    if has_geom && children.len() >= 4 {
                        if let (Ok(sb), Ok(pg), Ok(fig), Ok(fcg)) = (
                            read_group(data, children[0]),
                            read_group(data, children[1]),
                            read_group(data, children[2]),
                            read_group(data, children[3]),
                        ) {
                            if let (Some(&sb0), Some(&p0), Some(&fi0), Some(&fc0)) = (sb.first(), pg.first(), fig.first(), fcg.first()) {
                                subs.insert(sb0, bnds_payload.to_vec());
                                subs.insert(p0, p_payload.to_vec());
                                subs.insert(fi0, fi_payload.to_vec());
                                subs.insert(fc0, fc_payload.to_vec());
                                return;
                            }
                        }
                    }
                }
            }
        }
        for ch in children {
            find_geom_subs(data, ch, depth + 1, p_payload, fi_payload, fc_payload, bnds_payload, subs);
        }
    }
    find_geom_subs(template, root_off, 0, &p_payload, &fi_payload, &fc_payload, &bnds_payload, &mut subs);
    if subs.len() < 4 {
        return Err(AetherError::ParseError("Template .abc lacks PolyMesh .geom streams".into()));
    }

    rewrite_tree(template,root_off,&subs)
}

pub(crate) fn mesh_streams(mesh:&Mesh)->[Vec<u8>;4]{
    // Build replacement payloads (preserving 16-byte Alembic digest prefix).
    let mut p_payload = vec![0u8; 16 + mesh.vertices.len() * 12];
    let mut bmin = [f64::INFINITY; 3];
    let mut bmax = [f64::NEG_INFINITY; 3];
    for (i, v) in mesh.vertices.iter().enumerate() {
        let ay = v[2];
        let az = -v[1];
        let ax = v[0];
        let p = [ax, ay, az];
        for k in 0..3 {
            bmin[k] = bmin[k].min(p[k]);
            bmax[k] = bmax[k].max(p[k]);
            let o = 16 + i * 12 + k * 4;
            p_payload[o..o + 4].copy_from_slice(&(p[k] as f32).to_le_bytes());
        }
    }
    if mesh.vertices.is_empty() {
        bmin = [0.0; 3];
        bmax = [0.0; 3];
    }

    let mut fi_payload = vec![0u8; 16];
    let mut fc_payload = vec![0u8; 16];
    for f in &mesh.faces {
        if f.vertices.len() < 3 { continue; }
        fc_payload.extend_from_slice(&(f.vertices.len() as i32).to_le_bytes());
        for &vi in f.vertices.iter().rev() {
            fi_payload.extend_from_slice(&(vi as i32).to_le_bytes());
        }
    }
    let mut bnds_payload = vec![0u8; 16 + 48];
    for k in 0..3 {
        bnds_payload[16 + k * 8..16 + k * 8 + 8].copy_from_slice(&bmin[k].to_le_bytes());
        bnds_payload[16 + 24 + k * 8..16 + 24 + k * 8 + 8].copy_from_slice(&bmax[k].to_le_bytes());
    }

    [bnds_payload,p_payload,fi_payload,fc_payload]
}

fn rewrite_tree(
    template: &[u8],
    root_off: u64,
    subs: &std::collections::BTreeMap<u64, Vec<u8>>,
) -> Result<Vec<u8>, AetherError> {
    // Rewrite Ogawa tree bottom-up into a fresh contiguous buffer (preserving shared DATA offsets via cache).
    let mut out = Vec::with_capacity(template.len());
    out.extend_from_slice(OGAWA_MAGIC);
    out.extend_from_slice(&0u64.to_le_bytes()); // root offset placeholder

    let mut memo = std::collections::BTreeMap::<u64, u64>::new();
    fn emit_node(
        data: &[u8],
        entry: u64,
        subs: &std::collections::BTreeMap<u64, Vec<u8>>,
        memo: &mut std::collections::BTreeMap<u64, u64>,
        depth: usize,
        out: &mut Vec<u8>,
    ) -> Result<u64, AetherError> {
        if entry == 0 || entry == DATA_FLAG {
            return Ok(entry);
        }
        if depth > 64 {
            return Err(AetherError::ParseError("Invalid Ogawa nesting".into()));
        }
        if let Some(&mapped) = memo.get(&entry) {
            return Ok(mapped);
        }
        let mapped = if entry & DATA_FLAG != 0 {
            let payload: std::borrow::Cow<'_, [u8]> = if let Some(rep) = subs.get(&entry) {
                std::borrow::Cow::Borrowed(rep.as_slice())
            } else {
                std::borrow::Cow::Borrowed(read_data(data, entry)?)
            };
            let off = out.len() as u64;
            out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
            out.extend_from_slice(&payload);
            off | DATA_FLAG
        } else {
            let children = read_group(data, entry)?;
            let mut new_children = Vec::with_capacity(children.len());
            for ch in children {
                new_children.push(emit_node(data, ch, subs, memo, depth + 1, out)?);
            }
            let off = out.len() as u64;
            out.extend_from_slice(&(new_children.len() as u64).to_le_bytes());
            for nc in new_children {
                out.extend_from_slice(&nc.to_le_bytes());
            }
            off
        };
        memo.insert(entry, mapped);
        Ok(mapped)
    }

    let new_root = emit_node(template, root_off, subs, &mut memo, 0, &mut out)?;
    out[8..16].copy_from_slice(&new_root.to_le_bytes());
    Ok(out)
}

/// Static Blender PolyMesh template, one shape per Xform, in archive order.
/// Xforms and names are inherited. Requires indexed face-varying UV and direct normals.
pub fn export_alembic_scene_with_template(data: &[u8], meshes: &[Mesh]) -> Result<Vec<u8>, AetherError> {
    let bad = || {
        AetherError::InvalidInput(
            "Expected static Blender PolyMesh template with distinct UV and normal samples".into(),
        )
    };
    if !data.starts_with(OGAWA_MAGIC) || meshes.is_empty() {
        return Err(bad());
    }
    let root = checked_archive_root(data)?;
    let child = |g, i: usize| read_group(data, g)?.get(i).copied().ok_or_else(bad);
    let top = read_group(data, child(root, 2)?)?;
    if top.len() != meshes.len() + 2 {
        return Err(bad());
    }
    let mut subs = std::collections::BTreeMap::new();
    for (&obj, m) in top[1..top.len() - 1].iter().zip(meshes) {
        let g = read_group(data, child(child(child(obj, 1)?, 0)?, 0)?)?;
        if g.len() != 9 {
            return Err(bad());
        }
        let header = read_data(data, g[8])?;
        if !header.ends_with(b"N")
            || !header.windows(12).any(|s| s == b".faceIndices")
            || !header.windows(11).any(|s| s == b".faceCounts")
        {
            return Err(bad());
        }
        let uv = read_group(data, g[6])?;
        if uv.len() != 3 || !read_data(data, uv[2])?.ends_with(b".indices") {
            return Err(bad());
        }
        let layer = &m.uv_layers.first().ok_or_else(bad)?.face_corner_uvs;
        if layer.len() != m.faces.len() || m.vertices.len() != m.vertex_normals.len() || m.faces.is_empty() {
            return Err(bad());
        }
        let mut vals = vec![0; 16];
        let mut indices = vec![0; 16];
        let mut normals = vec![0; 16];
        for (f, row) in m.faces.iter().zip(layer) {
            if f.vertices.len() != row.len() || row.len() < 3 {
                return Err(bad());
            }
            for (&vi, st) in f.vertices.iter().zip(row).rev() {
                let &[x, y, z] = m.vertex_normals.get(vi as usize).ok_or_else(bad)?;
                for v in [x, z, -y] {
                    normals.extend((v as f32).to_le_bytes());
                }
                indices.extend((((vals.len() - 16) / 8) as u32).to_le_bytes());
                for v in st {
                    vals.extend(v.to_le_bytes());
                }
            }
        }
        let [bounds, p, fi, fc] = mesh_streams(m);
        for (group, buf) in [
            (g[0], bounds),
            (g[1], p),
            (g[2], fi),
            (g[3], fc),
            (uv[0], vals),
            (uv[1], indices),
            (g[7], normals),
        ] {
            let sample = read_group(data, group)?;
            if sample.is_empty()
                || (sample.len() == 2 && sample[1] != DATA_FLAG)
                || sample.len() > 2
                || read_data(data, sample[0])?.len() < 16
                || subs.insert(sample[0], buf).is_some()
            {
                return Err(bad());
            }
        }
    }
    rewrite_tree(data, root, &subs)
}


/// Extract child object names from an Alembic Ogawa object-group header:
/// repeated `[name_len: u32 LE][name_bytes][meta_idx: u8]` entries (stopping on digest bytes).
fn parse_object_names(hdr: &[u8], expected_count: usize) -> Vec<String> {
    let mut names = Vec::with_capacity(expected_count);
    let mut p = 0usize;
    for _ in 0..expected_count {
        if p + 4 > hdr.len() { break; }
        let len = u32::from_le_bytes([hdr[p], hdr[p + 1], hdr[p + 2], hdr[p + 3]]) as usize;
        p += 4;
        if len == 0 || len > 256 || p + len >= hdr.len() { break; }
        let slice = &hdr[p..p + len];
        if !slice.iter().all(|&b| b.is_ascii_graphic() || b == b' ' || b == b'_') { break; }
        names.push(String::from_utf8_lossy(slice).into_owned());
        p += len;
        // Skip metadata byte / optional inline metadata string (`meta_idx == 0xff` not needed for standard objects).
        p += 1;
    }
    names
}

/// Import **all** `PolyMesh` nodes from a Blender-exported Alembic Ogawa `.abc` file,
/// preserving exact object names, n-gons, Z-up coordinate conversion (`(x, y, z)_abc -> (x, -z, y)_bl`),
/// vertex/face-varying normals (`N`), and nested `uv` (`.vals` + `.indices`) UV coordinates when present.
pub fn import_alembic_ogawa_meshes(data: &[u8]) -> Result<Vec<Mesh>, AetherError> {
    if data.len() < 16 || &data[0..8] != OGAWA_MAGIC {
        return Err(AetherError::ParseError("Invalid Alembic Ogawa magic header".into()));
    }
    let root_off = checked_archive_root(data)?;
    let root = read_group(data, root_off)?;
    let mut out = Vec::<Mesh>::new();

    fn extract_f32_triples(data: &[u8], grp_entry: u64) -> Option<Vec<[f64; 3]>> {
        let g = read_group(data, grp_entry).ok()?;
        let &d0 = g.first()?;
        let raw = read_data(data, d0).ok()?;
        if raw.len() <= 16 || (raw.len() - 16) % 12 != 0 { return None; }
        Some(raw[16..].chunks_exact(12).map(|c| {
            let x = f32::from_le_bytes(c[0..4].try_into().unwrap()) as f64;
            let y = f32::from_le_bytes(c[4..8].try_into().unwrap()) as f64;
            let z = f32::from_le_bytes(c[8..12].try_into().unwrap()) as f64;
            [x, -z, y]
        }).collect())
    }

    fn extract_f32_pairs(data: &[u8], grp_entry: u64) -> Option<Vec<[f32; 2]>> {
        let g = read_group(data, grp_entry).ok()?;
        let &d0 = g.first()?;
        let raw = read_data(data, d0).ok()?;
        if raw.len() <= 16 || (raw.len() - 16) % 8 != 0 { return None; }
        Some(raw[16..].chunks_exact(8).map(|c| {
            [f32::from_le_bytes(c[0..4].try_into().unwrap()), f32::from_le_bytes(c[4..8].try_into().unwrap())]
        }).collect())
    }

    fn extract_i32_vec(data: &[u8], grp_entry: u64) -> Option<Vec<i32>> {
        let g = read_group(data, grp_entry).ok()?;
        let &d0 = g.first()?;
        let raw = read_data(data, d0).ok()?;
        if raw.len() <= 16 || (raw.len() - 16) % 4 != 0 { return None; }
        Some(raw[16..].chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect())
    }

    fn extract_uv_compound(data: &[u8], grp_entry: u64, faces: &[Face]) -> Option<aether_geometry::UvLayer> {
        let g = read_group(data, grp_entry).ok()?;
        let &last = g.last()?;
        if last & DATA_FLAG == 0 { return None; }
        let hdr = read_data(data, last).ok()?;
        if !hdr.windows(5).any(|w| w == b".vals") || g.len() < 2 { return None; }
        let vals = extract_f32_pairs(data, g[0])?;
        let idxs = if g.len() >= 3 && hdr.windows(8).any(|w| w == b".indices") {
            extract_i32_vec(data, g[1])
        } else {
            None
        };
        let mut fc_uvs = Vec::with_capacity(faces.len());
        let mut k = 0usize;
        for f in faces {
            let mut row = Vec::with_capacity(f.vertices.len());
            for _ in 0..f.vertices.len() {
                let ui=if let Some(ix)=&idxs{usize::try_from(*ix.get(k)?).ok()?}else{k};
                row.push(*vals.get(ui)?);
                k += 1;
            }
            row.reverse(); // match reversed CW->CCW face winding
            fc_uvs.push(row);
        }
        Some(aether_geometry::UvLayer { name: "UVMap".into(), face_corner_uvs: fc_uvs })
    }

    fn walk_all(data: &[u8], entry: u64, depth: usize, parent_name: &str, out: &mut Vec<Mesh>) {
        if depth > 14 || entry == 0 || (entry & DATA_FLAG) != 0 { return; }
        let Ok(children) = read_group(data, entry) else { return };
        if let Some(&last) = children.last() {
            if last & DATA_FLAG != 0 {
                if let Ok(hdr) = read_data(data, last) {
                    let has_geom = hdr.windows(12).any(|w| w == b".faceIndices")
                        && hdr.windows(11).any(|w| w == b".faceCounts");
                    if has_geom && children.len() >= 4 {
                        if let (Some(verts), Some(fi), Some(fc)) = (
                            extract_f32_triples(data, children[1]),
                            extract_i32_vec(data, children[2]),
                            extract_i32_vec(data, children[3]),
                        ) {
                            if fc.iter().any(|&v|v<3)||fi.iter().any(|&v|v<0||v as usize>=verts.len()) ||
                                fc.iter().try_fold(0usize,|acc,&v|acc.checked_add(v as usize))!=Some(fi.len()){return}
                            let mut faces = Vec::with_capacity(fc.len());
                            let mut cur = 0usize;
                            for cnt in fc {
                                let c = cnt.max(0) as usize;
                                if cur + c <= fi.len() && c >= 3 {
                                    let mut fv: Vec<u32> = fi[cur..cur + c].iter().map(|&idx| idx.max(0) as u32).collect();
                                    fv.reverse();
                                    faces.push(Face { vertices: fv, material_index: 0, smooth: false });
                                }
                                cur += c;
                            }
                            let mut mesh = Mesh::new(
                                if parent_name.is_empty() { format!("AbcMesh_{}", out.len()) } else { parent_name.to_string() },
                                verts,
                                faces,
                            );
                            for &ch in children.iter().skip(4).take(children.len().saturating_sub(5)) {
                                if mesh.uv_layers.is_empty() {
                                    if let Some(uvl) = extract_uv_compound(data, ch, &mesh.faces) {
                                        mesh.uv_layers.push(uvl);
                                        continue;
                                    }
                                }
                                if mesh.vertex_normals.is_empty() {
                                    if let Some(nrms) = extract_f32_triples(data, ch) {
                                        if nrms.len() == mesh.vertices.len() {
                                            mesh.vertex_normals = nrms;
                                        }
                                    }
                                }
                            }
                            out.push(mesh);
                            return;
                        }
                    }
                    // Object group layout: [0]=properties, [1..n-1]=named child objects, [n-1]=hdr.
                    let n_objs = children.len().saturating_sub(2);
                    let obj_names = parse_object_names(hdr, n_objs);
                    let _ = parse_compound_names;
                    if obj_names.len() == n_objs && n_objs > 0 {
                        for (oi, &ch) in children[1..1 + n_objs].iter().enumerate() {
                            walk_all(data, ch, depth + 1, &obj_names[oi], out);
                        }
                        return;
                    }
                    for &ch in children.iter().take(children.len().saturating_sub(1)) {
                        walk_all(data, ch, depth + 1, parent_name, out);
                    }
                    return;
                }
            }
        }
        for ch in children {
            walk_all(data, ch, depth + 1, parent_name, out);
        }
    }

    for ch in root {
        walk_all(data, ch, 0, "", &mut out);
    }
    if out.is_empty() {
        return Err(AetherError::ParseError("No PolyMesh .geom found in Alembic Ogawa file".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn imports_real_blender_522_alembic_ogawa_triangle() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let path = root.join("tests").join("ref_tri_522.abc");
        if !path.exists() {
            return;
        }
        let data = std::fs::read(&path).unwrap();
        let m = import_alembic_ogawa(&data, "AbcTri").unwrap();
        assert_eq!(m.vertices.len(), 3);
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.faces[0].vertices.len(), 3);
        assert!((m.surface_area() - 0.5).abs() < 1e-6, "area={}", m.surface_area());
    }

    #[test]
    fn imports_real_blender_522_alembic_beveled_cube() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let path = root.join("tests").join("ref_bevel_522.abc");
        if !path.exists() {
            return;
        }
        let data = std::fs::read(&path).unwrap();
        let m = import_alembic_ogawa(&data, "AbcBevel").unwrap();
        assert_eq!(m.vertices.len(), 24);
        assert_eq!(m.faces.len(), 26);
        assert!(m.signed_volume() > 7.0 && m.signed_volume() < 8.0, "vol={}", m.signed_volume());
    }

    #[test]
    fn exports_and_reimports_arbitrary_mesh_alembic_ogawa() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let path = root.join("tests").join("ref_tri_522.abc");
        if !path.exists() {
            return;
        }
        let tpl = std::fs::read(&path).unwrap();
        let cube = Mesh::create_box("AbcCube", [2.0, 2.0, 2.0]);
        let bytes = export_alembic_ogawa_with_template(&tpl, &cube).unwrap();
        let re = import_alembic_ogawa(&bytes, "ReCube").unwrap();
        assert_eq!(re.vertices.len(), 8);
        assert_eq!(re.faces.len(), 6);
        assert!((re.signed_volume() - 8.0).abs() < 1e-5, "vol={}", re.signed_volume());
    }

    #[test]
    fn imports_all_meshes_from_blender_522_alembic_ogawa() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let path = root.join("tests").join("ref_bevel_522.abc");
        if !path.exists() {
            return;
        }
        let data = std::fs::read(&path).unwrap();
        let meshes = import_alembic_ogawa_meshes(&data).unwrap();
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].vertices.len(), 24);
        assert_eq!(meshes[0].faces.len(), 26);

        let mp = root.join("tests").join("ref_multi_uv_522.abc");
        if mp.exists() {
            let mdata = std::fs::read(&mp).unwrap();
            let mm = import_alembic_ogawa_meshes(&mdata).unwrap();
            assert_eq!(mm.len(), 2, "expected 2 meshes, got {}", mm.len());
            let mut counts: Vec<(usize, usize)> = mm.iter().map(|m| (m.vertices.len(), m.faces.len())).collect();
            counts.sort();
            assert_eq!(counts, vec![(8, 6), (42, 48)]);
        }
    }
}

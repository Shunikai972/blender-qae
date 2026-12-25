//! Pure-Rust Alembic (`.abc`) Ogawa multi-frame sequence reader for:
//! - Animated `PolyMesh` sequences (`P`, `.faceIndices`, `.faceCounts` — constant or varying topology)
//! - `Curves` sequences (`P`, `nVertices`)
//! - `Points` sequences (`P`, `.ids`)
//! Converts Alembic Y-up to Blender Z-up (`(x, y, z)_abc -> (x, -z, y)_bl`) and reverses face winding.

#[path="codex_volumes/ogawa_index.rs"]
mod ogawa_index;
pub use ogawa_index::{OgawaFaceSetSample,OgawaClock,OgawaProperty,OgawaPointFrame,OgawaParam,OgawaValues,OgawaObject,OgawaIndex,OgawaXformFrame,OgawaTimeSelect,XformMatrix,inspect_ogawa};
use aether_core::AetherError;
use aether_geometry::{Face, Mesh};

const OGAWA_MAGIC: &[u8; 8] = b"Ogawa\xff\x00\x01";
const DATA_FLAG: u64 = 1u64 << 63;

#[derive(Debug, Clone)]
pub struct AbcMeshSequence {
    pub frames: Vec<Mesh>,
}

#[derive(Debug, Clone)]
pub struct AbcCurveSample {
    pub positions: Vec<[f64; 3]>,
    pub n_vertices: Vec<i32>,
    pub orders: Vec<u8>,
    pub knots: Vec<f32>,
    pub weights: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct AbcCurveSequence {
    pub samples: Vec<AbcCurveSample>,
    /// Native Ogawa curve type, wrap, basis and basis hint for each returned sample.
    /// None means the optional descriptor was absent.
    pub basis_and_type: Vec<Option<[u8;4]>>,
}

#[derive(Debug, Clone)]
pub struct AbcPointsSample {
    pub positions: Vec<[f64; 3]>,
    pub ids: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct AbcPointsSequence {
    pub samples: Vec<AbcPointsSample>,
}

#[derive(Debug, Clone, Default)]
pub struct AbcSceneSequences {
    pub meshes: Vec<AbcMeshSequence>,
    pub curves: Vec<AbcCurveSequence>,
    pub points: Vec<AbcPointsSequence>,
}

/// Animated 4x4 column-major transform track decoded from an Alembic `.xform` `.vals` property.
#[derive(Debug, Clone)]
pub struct AbcXformTrack {
    /// Translations in Blender Z-up coordinates (`(x, y, z)_abc -> (x, -z, y)_bl`) per sample.
    pub translations: Vec<[f64; 3]>,
    /// Raw Alembic 4x4 matrices (row-major 16 f64s as serialized by `Imath::M44d`).
    pub matrices_abc: Vec<[f64; 16]>,
}

fn decode_xform_vals(data: &[u8], entry: u64) -> Option<[f64; 16]> {
    let raw = read_data(data, entry).ok()?;
    // Alembic `.vals` sample: 16-byte digest + 16 f64 values (128 bytes) = 144 bytes (sometimes trailing op metadata).
    if raw.len() < 16 + 128 {
        return None;
    }
    let mut m = [0.0f64; 16];
    for (i, slot) in m.iter_mut().enumerate() {
        let o = 16 + i * 8;
        *slot = f64::from_le_bytes(raw[o..o + 8].try_into().unwrap());
    }
    Some(m)
}

/// Read all animated `.xform` `.vals` matrix tracks from an Alembic Ogawa archive.
pub fn import_alembic_ogawa_xforms(data: &[u8]) -> Result<Vec<AbcXformTrack>, AetherError> {
    if data.len() < 16 || &data[0..8] != OGAWA_MAGIC {
        return Err(AetherError::ParseError("Invalid Alembic Ogawa magic header".into()));
    }
    let root_off=crate::alembic::checked_archive_root(data)?;
    let root = read_group(data, root_off)?;
    let table=schedules(data,&root)?;
    let mut tracks = Vec::new();

    fn walk(data: &[u8], entry: u64, depth: usize, out: &mut Vec<AbcXformTrack>,table:&Schedules) {
        if depth > 14 || entry == 0 || (entry & DATA_FLAG) != 0 {
            return;
        }
        let Ok(children) = read_group(data, entry) else { return };
        if let Some(&last) = children.last() {
            if last & DATA_FLAG != 0 {
                if let Ok(hdr) = read_data(data, last) {
                    if compound_has_token(hdr, b".vals") && compound_has_token(hdr, b".ops") {
                        // Scan child property groups for `.vals` (array/scalar 144-byte M44d samples).
                        for &ch in children.iter().take(children.len() - 1) {
                            let Ok(samples) = read_group(data, ch) else { continue };
                            let mut mats = Vec::new();
                            for s in physical_to_logical(samples,ch,table) {
                                if s & DATA_FLAG == 0 { continue; }
                                if let Some(m) = decode_xform_vals(data, s) {
                                    mats.push(m);
                                }
                            }
                            if !mats.is_empty() {
                                let translations = mats
                                    .iter()
                                    .map(|m| [m[12], -m[14], m[13]])
                                    .collect();
                                out.push(AbcXformTrack { translations, matrices_abc: mats });
                                return;
                            }
                        }
                    }
                }
            }
        }
        for ch in children {
            walk(data, ch, depth + 1, out,table);
        }
    }

    for ch in root {
        walk(data, ch, 0, &mut tracks,&table);
    }
    Ok(tracks)
}

fn read_u64(data: &[u8], off: usize) -> Result<u64, AetherError> {
    let sl = data
        .get(off..off + 8)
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
        .ok_or_else(|| AetherError::ParseError("Ogawa truncated DATA payload".into()))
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
        return Err(AetherError::ParseError("Ogawa implausible group count".into()));
    }
    let mut out = Vec::with_capacity(cnt);
    for i in 0..cnt {
        out.push(read_u64(data, off + 8 + i * 8)?);
    }
    Ok(out)
}

type Schedules=std::collections::BTreeMap<u64,(usize,usize,usize)>;
fn schedules(data:&[u8],root:&[u64])->Result<Schedules,AetherError>{
    // Older synthetic property-only unit fixtures have no archive/time index.
    let mut result=Schedules::new();if root.len()!=6{return Ok(result)}
    let mut bytes=256usize<<20;let mut total=1_000_000usize;
    for o in inspect_ogawa(data)?.objects{for p in o.properties.values(){
        total=total.checked_sub(p.count).ok_or_else(||AetherError::ParseError("Too many logical Alembic samples".into()))?;
        for i in 0..p.count{let b=p.payload(i).ok_or_else(||AetherError::ParseError("Missing Alembic logical sample".into()))?;
            bytes=bytes.checked_sub(b.len()).ok_or_else(||AetherError::ParseError("Expanded Alembic sample limit; use inspect_ogawa".into()))?;
        }
        result.insert(p.group,p.schedule());
    }} Ok(result)
}
fn physical_to_logical(ch:Vec<u64>,entry:u64,table:&Schedules)->Vec<u64>{
    if let Some(&(count,first,last))=table.get(&entry){if !ch.is_empty(){
        return (0..count).filter_map(|i|ch.get(if ch.len()==1||i<first{0}else{i.min(last)-first+1}).copied()).collect()
    }} ch
}
fn array_sample_entries(data:&[u8],group_entry:u64,table:&Schedules)->Vec<u64>{
    let Ok(ch)=read_group(data,group_entry) else{return vec![]};physical_to_logical(ch.into_iter().step_by(2).collect(),group_entry,table)
}

fn decode_f32_triples(data: &[u8], entry: u64) -> Option<Vec<[f64; 3]>> {
    let raw = read_data(data, entry).ok()?;
    if raw.is_empty() {return Some(Vec::new())}
    if raw.len() < 16 {return None;}
    let body = &raw[16..];
    if body.len() % 12 != 0 {
        return None;
    }
    Some(
        body.chunks_exact(12)
            .map(|c| {
                let x = f32::from_le_bytes(c[0..4].try_into().unwrap()) as f64;
                let y = f32::from_le_bytes(c[4..8].try_into().unwrap()) as f64;
                let z = f32::from_le_bytes(c[8..12].try_into().unwrap()) as f64;
                [x, -z, y]
            })
            .collect(),
    )
}

fn decode_i32_vec(data: &[u8], entry: u64) -> Option<Vec<i32>> {
    let raw = read_data(data, entry).ok()?;
    if raw.is_empty() {return Some(Vec::new())}
    if raw.len() < 16 {return None;}
    let body = &raw[16..];
    if body.len() % 4 != 0 {
        return None;
    }
    Some(
        body.chunks_exact(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
            .collect(),
    )
}

fn decode_u64_vec(data: &[u8], entry: u64) -> Option<Vec<u64>> {
    let raw = read_data(data, entry).ok()?;
    if raw.is_empty() {return Some(Vec::new())}
    if raw.len() < 16 {return None;}
    let body = &raw[16..];
    if body.len() % 8 != 0 {
        return None;
    }
    Some(
        body.chunks_exact(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
            .collect(),
    )
}

fn decode_f32_vec(data: &[u8], entry: u64) -> Option<Vec<f32>> {
    let raw = read_data(data, entry).ok()?;
    if raw.is_empty() {return Some(Vec::new())}
    if raw.len() < 16 {return None;}
    let body = &raw[16..];
    if body.len() % 4 != 0 {
        return None;
    }
    Some(
        body.chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect(),
    )
}

fn decode_u8_vec(data: &[u8], entry: u64) -> Option<Vec<u8>> {
    let raw = read_data(data, entry).ok()?;
    if raw.len() < 16 {
        return None;
    }
    Some(raw[16..].to_vec())
}

/// Extract ordered property names from an Ogawa compound property header (handles `.selfBnds`, `P`, `nVertices`, etc.).
fn compound_has_token(hdr: &[u8], token: &[u8]) -> bool {
    hdr.windows(token.len()).any(|w| w == token)
}

fn parse_ogawa_properties(hdr: &[u8]) -> Vec<(String,u32)> {
    // Ogawa CompoundPropertyHeader: sequence of [info: u32 LE][if (info & 3) != 0: ts_or_meta: u8][name_len: u8][name: ASCII].
    for start in [0usize, 1] {
        let mut p = start;
        let mut names = Vec::new();
        let mut ok = true;
        while p + 5 <= hdr.len() {
            let info = u32::from_le_bytes(hdr[p..p + 4].try_into().unwrap());
            p += 4;
            if (info & 0x03) != 0 {
                if p >= hdr.len() { ok = false; break; }
                p += 1;
                if info & 0x100 != 0 {p+=1;}
                if info & 0x200 != 0 {p+=2;}
            }
            if p >= hdr.len() { ok = false; break; }
            let nlen = hdr[p] as usize;
            p += 1;
            if nlen == 0 || p + nlen > hdr.len() { ok = false; break; }
            let slice = &hdr[p..p + nlen];
            if !slice.iter().all(|&b| (0x20..0x7F).contains(&b)) { ok = false; break; }
            names.push((String::from_utf8_lossy(slice).into_owned(),info));
            p += nlen;
        }
        if ok && p == hdr.len() && !names.is_empty() {
            return names;
        }
        // Also accept when trailing bytes are padding/footer if we already decoded known properties.
        if names.iter().any(|(n,_)| matches!(n.as_str(),"nVertices"|".faceIndices"|".ids"|".pointIds")) {
            return names;
        }
    }
    Vec::new()
}

fn find_child_by_order(hdr: &[u8], children: &[u64], target: &[u8]) -> Option<u64> {
    let target_s = std::str::from_utf8(target).ok()?;
    let n = children.len().saturating_sub(1);
    let names = parse_ogawa_properties(hdr);
    names
        .iter()
        .position(|(name,_)| name == target_s)
        .filter(|&idx| idx < n)
        .map(|idx| children[idx])
}

fn read_parameters(data:&[u8],hdr:&[u8],children:&[u64],si:usize,m:&mut Mesh,table:&Schedules){
    let sample=|entry|{
        let samples=array_sample_entries(data,entry,table);
        samples.get(si).or_else(||samples.last()).copied()
    };
    let mut params=vec![];
    if let Some(uv)=find_child_by_order(hdr,children,b"uv"){params.push((("UVMap".to_owned(),0u32),uv));}
    if let Some(arb)=find_child_by_order(hdr,children,b".arbGeomParams"){
        if let Ok(g)=read_group(data,arb){
            if let Some(ah)=g.last().and_then(|&e|read_data(data,e).ok()){
                params.extend(parse_ogawa_properties(ah).into_iter().zip(g));
            }
        }
    }
    let corners:usize=m.faces.iter().map(|f|f.vertices.len()).sum();
    for ((name,info),entry) in params {
        let Ok(group)=read_group(data,entry) else{continue};
        if info&3==0 && group.len()==3 && group.last().and_then(|&e|read_data(data,e).ok()).is_some_and(|h|{
                let props=parse_ogawa_properties(h);
                props.len()==2 && props[0].0==".vals" && props[0].1 & 0xff0f0==0x20a0 && props[1].0==".indices"
            }){
            let Some(v)=sample(group[0]).and_then(|e|decode_f32_vec(data,e)) else{continue};
            let Some(ix)=sample(group[1]).and_then(|e|decode_i32_vec(data,e)) else{continue};
            if ix.len()!=corners || v.len()%2!=0 || ix.iter().any(|&j|j<0 || j as usize>=v.len()/2){continue}
            let mut k=0;
            let mut rows=vec![];
            for f in &m.faces{
                let next=k+f.vertices.len();
                rows.push(ix[k..next].iter().rev().map(|&j|{let i=j as usize*2;[v[i],v[i+1]]}).collect());
                k=next;
            }
            m.uv_layers.push(aether_geometry::UvLayer{name,face_corner_uvs:rows});
        }else if let Some(v)=sample(entry).and_then(|e|decode_f32_vec(data,e)){
            if info & 0xff0f0==0x10a0 && v.len()==m.vertices.len(){
                m.custom_attributes.push(aether_geometry::CustomAttribute{name,domain:"POINT".into(),values:aether_geometry::AttributeValues::Float(v)});
            }else if info & 0xff0f0==0x40a0 && v.len()==4*corners{
                let mut colors=vec![[0.;4];m.vertices.len()];
                for (&j,c) in m.faces.iter().flat_map(|f|f.vertices.iter().rev()).zip(v.chunks_exact(4)){
                    colors[j as usize].copy_from_slice(c);
                }
                m.vertex_colors.insert(name,colors);
            }
        }
    }
}

/// Read all multi-frame `PolyMesh`, `Curves`, and `Points` sequences from an Alembic Ogawa archive.
pub fn import_alembic_ogawa_sequences(data: &[u8]) -> Result<AbcSceneSequences, AetherError> {
    if data.len() < 16 || &data[0..8] != OGAWA_MAGIC {
        return Err(AetherError::ParseError("Invalid Alembic Ogawa magic header".into()));
    }
    let root_off=crate::alembic::checked_archive_root(data)?;
    let root = read_group(data, root_off)?;
    let table=schedules(data,&root)?;
    let mut out = AbcSceneSequences::default();

    fn walk(data: &[u8], entry: u64, depth: usize, out: &mut AbcSceneSequences,table:&Schedules) {
        if depth > 14 || entry == 0 || (entry & DATA_FLAG) != 0 {
            return;
        }
        let Ok(children) = read_group(data, entry) else { return };
        if let Some(&last) = children.last() {
            if last & DATA_FLAG != 0 {
                if let Ok(hdr) = read_data(data, last) {
                    let is_mesh = compound_has_token(hdr, b".faceIndices") && compound_has_token(hdr, b".faceCounts");
                    let is_curves = !is_mesh && compound_has_token(hdr, b"nVertices");
                    let is_points = !is_mesh && !is_curves && (compound_has_token(hdr,b".pointIds") || compound_has_token(hdr, b".ids"));

                    if is_mesh && children.len() >= 4 {
                        // Standard AbcGeom_PolyMesh_v1 layout: [0]=.selfBnds, [1]=P, [2]=.faceIndices, [3]=.faceCounts
                        let p_samples = array_sample_entries(data,children[1],table);
                        let fi_samples = array_sample_entries(data,children[2],table);
                        let fc_samples = array_sample_entries(data,children[3],table);
                        let mut frames = Vec::new();
                        for (si, &pe) in p_samples.iter().enumerate() {
                            let Some(verts) = decode_f32_triples(data, pe) else { continue };
                            let fie = fi_samples.get(si).or_else(|| fi_samples.last()).copied();
                            let fce = fc_samples.get(si).or_else(|| fc_samples.last()).copied();
                            let (Some(fi), Some(fc)) = (fie.and_then(|e| decode_i32_vec(data, e)), fce.and_then(|e| decode_i32_vec(data, e))) else {
                                continue;
                            };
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
                            if cur!=fi.len() || fi.iter().any(|&v|v<0 || v as usize>=verts.len()){continue}
                            let mut mesh=Mesh::new(format!("AbcSeq_{}_f{}",out.meshes.len(),si),verts,faces);
                            read_parameters(data,hdr,&children,si,&mut mesh,table);
                            frames.push(mesh);
                        }
                        if !frames.is_empty() {
                            out.meshes.push(AbcMeshSequence { frames });
                            return;
                        }
                    } else if is_curves && children.len() >= 3 {
                        let p_child = find_child_by_order(hdr, &children, b"P").unwrap_or(children[1]);
                        let nv_child = find_child_by_order(hdr, &children, b"nVertices").unwrap_or(children[2]);
                        let mut p_samples = array_sample_entries(data,p_child,table);
                        let mut nv_samples = array_sample_entries(data,nv_child,table);
                        if p_samples.is_empty() || decode_f32_triples(data, p_samples[0]).is_none() {
                            // Fallback scan over children when optional props precede P/nVertices.
                            for &ch in children.iter().take(children.len() - 1) {
                                let s = array_sample_entries(data,ch,table);
                                if !s.is_empty() && decode_f32_triples(data, s[0]).is_some() {
                                    p_samples = s;
                                    break;
                                }
                            }
                        }
                        if nv_samples.is_empty() || decode_i32_vec(data, nv_samples[0]).is_none() {
                            for &ch in children.iter().take(children.len() - 1) {
                                if ch == p_child { continue; }
                                let s = array_sample_entries(data,ch,table);
                                if !s.is_empty() && decode_i32_vec(data, s[0]).is_some() {
                                    nv_samples = s;
                                    break;
                                }
                            }
                        }
                        let basis_samples=find_child_by_order(hdr,&children,b"curveBasisAndType").and_then(|entry|Some(physical_to_logical(read_group(data,entry).ok()?,entry,table))).unwrap_or_default();
                        let mut basis_and_type=Vec::new();
                        let orders_samples = find_child_by_order(hdr, &children, b".orders")
                            .map(|c| array_sample_entries(data,c,table)).unwrap_or_default();
                        let knots_samples = find_child_by_order(hdr, &children, b".knots")
                            .map(|c| array_sample_entries(data,c,table)).unwrap_or_default();
                        let pw_samples = find_child_by_order(hdr, &children, b"w")
                            .map(|c| array_sample_entries(data,c,table)).unwrap_or_default();
                        let mut samples = Vec::new();
                        for (si, &pe) in p_samples.iter().enumerate() {
                            let Some(positions) = decode_f32_triples(data, pe) else { continue };
                            let nve = nv_samples.get(si).or_else(|| nv_samples.first()).copied();
                            let n_vertices = nve.and_then(|e| decode_i32_vec(data, e)).unwrap_or_default();
                            let orders = orders_samples.get(si).or_else(|| orders_samples.first())
                                .and_then(|&e| decode_u8_vec(data, e)).unwrap_or_default();
                            let knots = knots_samples.get(si).or_else(|| knots_samples.first())
                                .and_then(|&e| decode_f32_vec(data, e)).unwrap_or_default();
                            let weights = pw_samples.get(si).or_else(|| pw_samples.first())
                                .and_then(|&e| decode_f32_vec(data, e)).unwrap_or_default();
                            if !n_vertices.is_empty() && n_vertices.iter().all(|&x|x>=0)
                                && n_vertices.iter().try_fold(0usize,|acc,&x|acc.checked_add(x as usize))==Some(positions.len()) {
                                let typ=basis_samples.get(si).or_else(||basis_samples.last()).and_then(|&e|read_data(data,e).ok()).and_then(|raw|raw.get(16..)?.try_into().ok());
                                basis_and_type.push(typ);
                                samples.push(AbcCurveSample { positions, n_vertices, orders, knots, weights });
                            }
                        }
                        if !samples.is_empty() {
                            out.curves.push(AbcCurveSequence { samples,basis_and_type });
                            return;
                        }
                    } else if is_points && children.len() >= 3 {
                        let p_child = find_child_by_order(hdr, &children, b"P").unwrap_or(children[1]);
                        let id_child = find_child_by_order(hdr,&children,b".pointIds").or_else(||find_child_by_order(hdr, &children, b".ids")).unwrap_or(children[2]);
                        let p_samples = array_sample_entries(data,p_child,table);
                        let id_samples = array_sample_entries(data,id_child,table);
                        let mut samples = Vec::new();
                        for (si, &pe) in p_samples.iter().enumerate() {
                            let Some(positions) = decode_f32_triples(data, pe) else { continue };
                            let ids = id_samples
                                .get(si)
                                .or_else(|| id_samples.first())
                                .and_then(|&e| decode_u64_vec(data, e))
                                .unwrap_or_default();
                            samples.push(AbcPointsSample { positions, ids });
                        }
                        if !samples.is_empty() {
                            out.points.push(AbcPointsSequence { samples });
                            return;
                        }
                    }
                }
            }
        }
        for ch in children {
            walk(data, ch, depth + 1, out,table);
        }
    }

    for ch in root {
        walk(data, ch, 0, &mut out,&table);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_data(buf: &mut Vec<u8>, payload: &[u8]) -> u64 {
        let off = buf.len() as u64;
        buf.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        buf.extend_from_slice(payload);
        off | DATA_FLAG
    }

    fn push_group(buf: &mut Vec<u8>, entries: &[u64]) -> u64 {
        let off = buf.len() as u64;
        buf.extend_from_slice(&(entries.len() as u64).to_le_bytes());
        for &e in entries {
            buf.extend_from_slice(&e.to_le_bytes());
        }
        off
    }

    fn prop_sample_array(buf: &mut Vec<u8>, body: &[u8]) -> u64 {
        let mut payload = vec![0u8; 16]; // 16-byte Alembic digest
        payload.extend_from_slice(body);
        let d = push_data(buf, &payload);
        let dims = push_data(buf, &[]);
        push_group(buf, &[d, dims])
    }

    fn push_prop_hdr(out: &mut Vec<u8>, name: &str) {
        // info=0 (no trailing ts/meta byte), name_len, ASCII name
        out.extend_from_slice(&0u32.to_le_bytes());
        out.push(name.len() as u8);
        out.extend_from_slice(name.as_bytes());
    }

    /// Blender 5.2.2 LTS leaves `.knots` empty in exported `.abc` NURBS curves; verify that
    /// non-empty `.knots`, `.orders`, and `w` arrays decode accurately per Ogawa header order.
    #[test]
    fn decodes_synthetic_nurbs_knots_orders_and_weights() {
        let mut buf = Vec::new();
        buf.extend_from_slice(OGAWA_MAGIC);
        buf.extend_from_slice(&0u64.to_le_bytes()); // root patch

        let mut p_body = Vec::new();
        for pt in [[0.0f32, 0.0, 0.0], [1.0, 2.0, 0.0], [2.0, 1.0, 1.0], [3.0, 0.0, 2.0]] {
            for c in pt { p_body.extend_from_slice(&c.to_le_bytes()); }
        }
        let p_g = prop_sample_array(&mut buf, &p_body);
        let nv_g = prop_sample_array(&mut buf, &4i32.to_le_bytes());
        let ord_g = prop_sample_array(&mut buf, &[3u8]);
        let knots_expected = [0.0f32, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
        let mut k_body = Vec::new();
        for k in knots_expected { k_body.extend_from_slice(&k.to_le_bytes()); }
        let k_g = prop_sample_array(&mut buf, &k_body);
        let w_expected = [1.0f32, 2.5, 0.5, 1.0];
        let mut w_body = Vec::new();
        for w in w_expected { w_body.extend_from_slice(&w.to_le_bytes()); }
        let w_g = prop_sample_array(&mut buf, &w_body);

        let mut hdr = Vec::new();
        for name in ["P", "nVertices", ".orders", ".knots", "w"] {
            push_prop_hdr(&mut hdr, name);
        }
        let hdr_d = push_data(&mut buf, &hdr);
        let curve_g = push_group(&mut buf, &[p_g, nv_g, ord_g, k_g, w_g, hdr_d]);
        let root_g = push_group(&mut buf, &[curve_g]);
        buf[8..16].copy_from_slice(&root_g.to_le_bytes());

        let seqs = import_alembic_ogawa_sequences(&buf).unwrap();
        assert_eq!(seqs.curves.len(), 1);
        let s = &seqs.curves[0].samples[0];
        assert_eq!(s.n_vertices, vec![4]);
        assert_eq!(s.orders, vec![3]);
        assert_eq!(s.knots, knots_expected);
        assert_eq!(s.weights, w_expected);
        assert_eq!(s.positions[1], [1.0, 0.0, 2.0]); // Y-up -> Z-up
    }
}

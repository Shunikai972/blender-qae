//! Pure-Rust Autodesk FBX 7.4 Binary (`Kaydara FBX Binary`) exporter.
//! Conforms to the FBX 7400 binary node layout (32-bit offsets, little-endian, raw or zlib typed arrays),
//! directly readable by Blender 5.2.2 LTS `bpy.ops.import_scene.fbx` with zero C/unsafe code.

#[path="codex_rigs/fbx_layers.rs"]
mod rig_layers;

use aether_geometry::Mesh;

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}

enum FbxProp<'a> {
    I32(i32),
    I64(i64),
    F64(f64),
    Str(&'a str),
    RawStr(&'a [u8]),
    F64Arr(&'a [f64]),
    F32Arr(&'a [f32]),
    I64Arr(&'a [i64]),
    I32Arr(&'a [i32]),
}

fn write_array(out: &mut Vec<u8>, tag: u8, count: usize, bytes: impl Iterator<Item = u8>) {
    out.push(tag);
    push_u32(out, count as u32);
    let offset = out.len();
    out.extend([0; 8]);
    out.extend(bytes);
    let raw = &out[offset + 8..];
    if raw.len() >= 256 {
        let zip = crate::zlib_compress_fixed_lz77(raw);
        if zip.len() < raw.len() {
            out.truncate(offset + 8);
            out[offset] = 1;
            out.extend(zip);
        }
    }
    let size = (out.len() - offset - 8) as u32;
    out[offset + 4..offset + 8].copy_from_slice(&size.to_le_bytes());
}

impl FbxProp<'_> {
    fn write(&self, out: &mut Vec<u8>) {
        match *self {
            FbxProp::I32(v) => {
                out.push(b'I');
                push_i32(out, v);
            }
            FbxProp::I64(v) => {
                out.push(b'L');
                push_i64(out, v);
            }
            FbxProp::F64(v) => {
                out.push(b'D');
                out.extend_from_slice(&v.to_le_bytes());
            }
            FbxProp::Str(s) => {
                out.push(b'S');
                push_u32(out, s.len() as u32);
                out.extend_from_slice(s.as_bytes());
            }
            FbxProp::RawStr(b) => {
                out.push(b'S');
                push_u32(out, b.len() as u32);
                out.extend_from_slice(b);
            }
            FbxProp::F64Arr(arr) => write_array(out, b'd', arr.len(), arr.iter().flat_map(|x| x.to_le_bytes())),
            FbxProp::F32Arr(arr) => write_array(out, b'f', arr.len(), arr.iter().flat_map(|x| x.to_le_bytes())),
            FbxProp::I64Arr(arr) => write_array(out, b'l', arr.len(), arr.iter().flat_map(|x| x.to_le_bytes())),
            FbxProp::I32Arr(arr) => write_array(out, b'i', arr.len(), arr.iter().flat_map(|x| x.to_le_bytes())),
        }
    }
}

fn write_node<F>(out: &mut Vec<u8>, name: &str, props: &[FbxProp<'_>], has_children: bool, write_children: F)
where
    F: FnOnce(&mut Vec<u8>),
{
    let hdr_pos = out.len();
    push_u32(out, 0); // end_offset placeholder
    push_u32(out, props.len() as u32);
    push_u32(out, 0); // prop_list_len placeholder
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
    let props_start = out.len();
    for p in props {
        p.write(out);
    }
    let props_len = (out.len() - props_start) as u32;
    out[hdr_pos + 8..hdr_pos + 12].copy_from_slice(&props_len.to_le_bytes());
    if has_children {
        write_children(out);
        // 13-byte null record closing nested node list
        out.extend_from_slice(&[0u8; 13]);
    }
    let end_off = out.len() as u32;
    out[hdr_pos..hdr_pos + 4].copy_from_slice(&end_off.to_le_bytes());
}

fn fbx_name(name: &str, class: &str) -> Vec<u8> {
    let mut b = name.as_bytes().to_vec();
    b.push(0x00);
    b.push(0x01);
    b.extend_from_slice(class.as_bytes());
    b
}

/// Export one or more meshes as an Autodesk FBX 7.4 binary file (`Kaydara FBX Binary`).
pub fn export_fbx_binary(meshes: &[(&str, &Mesh)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4096);
    // 27-byte FBX 7.4 binary header: "Kaydara FBX Binary  \0\x1a\0" + uint32 version 7400
    out.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    push_u32(&mut out, 7400);

    write_node(&mut out, "FBXHeaderExtension", &[], true, |o| {
        write_node(o, "FBXHeaderVersion", &[FbxProp::I32(1003)], false, |_| {});
        write_node(o, "FBXVersion", &[FbxProp::I32(7400)], false, |_| {});
    });

    write_node(&mut out, "GlobalSettings", &[], true, |o| {
        write_node(o, "Version", &[FbxProp::I32(1000)], false, |_| {});
        write_node(o, "Properties70", &[], true, |p| {
            // UpAxis = Z (2), FrontAxis = Y (1), CoordAxis = X (0) -> Blender Z-up
            write_node(p, "P", &[FbxProp::Str("UpAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(2)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UpAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UnitScaleFactor"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(100.0)], false, |_| {});
        });
    });

    write_node(&mut out, "Objects", &[], true, |o| {
        for (idx, &(name, mesh)) in meshes.iter().enumerate() {
            let geom_id = 1_000_000_i64 + idx as i64 * 2;
            let model_id = geom_id + 1;
            let g_name = fbx_name(name, "Geometry");
            let m_name = fbx_name(name, "Model");

            let verts_f64: Vec<f64> = mesh.vertices.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
            let mut p_idx = Vec::new();
            for f in &mesh.faces {
                let n = f.vertices.len();
                if n < 3 { continue; }
                for (i, &vi) in f.vertices.iter().enumerate() {
                    if i + 1 == n {
                        p_idx.push(-(vi as i32) - 1);
                    } else {
                        p_idx.push(vi as i32);
                    }
                }
            }

            write_node(o, "Geometry", &[FbxProp::I64(geom_id), FbxProp::RawStr(&g_name), FbxProp::Str("Mesh")], true, |g| {
                write_node(g, "Vertices", &[FbxProp::F64Arr(&verts_f64)], false, |_| {});
                write_node(g, "PolygonVertexIndex", &[FbxProp::I32Arr(&p_idx)], false, |_| {});
                write_node(g, "GeometryVersion", &[FbxProp::I32(124)], false, |_| {});

                // LayerElementNormal (ByPolygonVertex, Direct)
                let mut normals_flat = Vec::with_capacity(p_idx.len() * 3);
                for (fi, f) in mesh.faces.iter().enumerate() {
                    if f.vertices.len() < 3 { continue; }
                    let fnrm = mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]);
                    for &vi in &f.vertices {
                        let n = if f.smooth {
                            mesh.vertex_normals.get(vi as usize).copied().unwrap_or(fnrm)
                        } else {
                            fnrm
                        };
                        normals_flat.extend_from_slice(&n);
                    }
                }
                if !normals_flat.is_empty() {
                    write_node(g, "LayerElementNormal", &[FbxProp::I32(0)], true, |ln| {
                        write_node(ln, "Version", &[FbxProp::I32(101)], false, |_| {});
                        write_node(ln, "Name", &[FbxProp::Str("")], false, |_| {});
                        write_node(ln, "MappingInformationType", &[FbxProp::Str("ByPolygonVertex")], false, |_| {});
                        write_node(ln, "ReferenceInformationType", &[FbxProp::Str("Direct")], false, |_| {});
                        write_node(ln, "Normals", &[FbxProp::F64Arr(&normals_flat)], false, |_| {});
                    });
                }

                // LayerElementUV (ByPolygonVertex, IndexToDirect) from first UV layer if present
                let has_uv = mesh.uv_layers.first().is_some_and(|l| l.face_corner_uvs.len() == mesh.faces.len());
                if let Some(uvl) = mesh.uv_layers.first().filter(|_| has_uv) {
                    let mut uv_flat = Vec::<f64>::new();
                    let mut uv_idx = Vec::<i32>::new();
                    for (fi, f) in mesh.faces.iter().enumerate() {
                        if f.vertices.len() < 3 { continue; }
                        for ci in 0..f.vertices.len() {
                            let uv = uvl.face_corner_uvs[fi].get(ci).copied().unwrap_or([0.0, 0.0]);
                            uv_idx.push((uv_flat.len() / 2) as i32);
                            uv_flat.push(uv[0] as f64);
                            uv_flat.push(uv[1] as f64);
                        }
                    }
                    let uvn = if uvl.name.is_empty() { "UVMap" } else { uvl.name.as_str() };
                    write_node(g, "LayerElementUV", &[FbxProp::I32(0)], true, |lu| {
                        write_node(lu, "Version", &[FbxProp::I32(101)], false, |_| {});
                        write_node(lu, "Name", &[FbxProp::Str(uvn)], false, |_| {});
                        write_node(lu, "MappingInformationType", &[FbxProp::Str("ByPolygonVertex")], false, |_| {});
                        write_node(lu, "ReferenceInformationType", &[FbxProp::Str("IndexToDirect")], false, |_| {});
                        write_node(lu, "UV", &[FbxProp::F64Arr(&uv_flat)], false, |_| {});
                        write_node(lu, "UVIndex", &[FbxProp::I32Arr(&uv_idx)], false, |_| {});
                    });
                }

                if !normals_flat.is_empty() || has_uv {
                    write_node(g, "Layer", &[FbxProp::I32(0)], true, |lay| {
                        write_node(lay, "Version", &[FbxProp::I32(100)], false, |_| {});
                        if !normals_flat.is_empty() {
                            write_node(lay, "LayerElement", &[], true, |le| {
                                write_node(le, "Type", &[FbxProp::Str("LayerElementNormal")], false, |_| {});
                                write_node(le, "TypedIndex", &[FbxProp::I32(0)], false, |_| {});
                            });
                        }
                        if has_uv {
                            write_node(lay, "LayerElement", &[], true, |le| {
                                write_node(le, "Type", &[FbxProp::Str("LayerElementUV")], false, |_| {});
                                write_node(le, "TypedIndex", &[FbxProp::I32(0)], false, |_| {});
                            });
                        }
                    });
                }
            });

            write_node(o, "Model", &[FbxProp::I64(model_id), FbxProp::RawStr(&m_name), FbxProp::Str("Mesh")], true, |m| {
                write_node(m, "Version", &[FbxProp::I32(232)], false, |_| {});
                write_node(m, "Shading", &[FbxProp::I32(1)], false, |_| {});
                write_node(m, "Culling", &[FbxProp::Str("CullingOff")], false, |_| {});
            });
        }
    });

    write_node(&mut out, "Connections", &[], true, |o| {
        for idx in 0..meshes.len() {
            let geom_id = 1_000_000_i64 + idx as i64 * 2;
            let model_id = geom_id + 1;
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(model_id), FbxProp::I64(0)], false, |_| {});
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(geom_id), FbxProp::I64(model_id)], false, |_| {});
        }
    });

    // Top-level null record + standard footer padding
    out.extend_from_slice(&[0u8; 13]);
    out
}

/// Pure-Rust Autodesk FBX 7.4 Binary reader (`Kaydara FBX Binary`, raw or zlib `d`/`i` arrays).
/// Extracts every `Geometry` node (`Vertices` + `PolygonVertexIndex`) preserving exact n-gons.
pub fn import_fbx_binary(bytes: &[u8]) -> Result<Vec<Mesh>, aether_core::AetherError> {
    use aether_core::AetherError;
    use aether_geometry::Face;

    const MAGIC: &[u8] = b"Kaydara FBX Binary  \x00\x1a\x00";
    if bytes.len() < 27 || &bytes[0..23] != MAGIC {
        return Err(AetherError::ParseError("Invalid FBX binary magic".into()));
    }
    let version = u32::from_le_bytes(bytes[23..27].try_into().unwrap());
    let is_v75 = version >= 7500;

    fn read_str(b: &[u8], off: &mut usize) -> Option<String> {
        let len = u32::from_le_bytes(b.get(*off..*off + 4)?.try_into().ok()?) as usize;
        *off += 4;
        let sl = b.get(*off..*off + len)?;
        *off += len;
        let clean = sl.split(|&c| c == 0).next().unwrap_or(sl);
        Some(String::from_utf8_lossy(clean).into_owned())
    }

    fn read_node_hdr(b: &[u8], pos: usize, is_v75: bool) -> Option<(u64, u64, u64, String, usize)> {
        if is_v75 {
            if pos + 25 > b.len() { return None; }
            let end_off = u64::from_le_bytes(b[pos..pos + 8].try_into().ok()?);
            let num_props = u64::from_le_bytes(b[pos + 8..pos + 16].try_into().ok()?);
            let prop_len = u64::from_le_bytes(b[pos + 16..pos + 24].try_into().ok()?);
            let name_len = b[pos + 24] as usize;
            if end_off == 0 { return Some((0, 0, 0, String::new(), pos + 25)); }
            let name_end = pos + 25 + name_len;
            let name = String::from_utf8_lossy(b.get(pos + 25..name_end)?).into_owned();
            Some((end_off, num_props, prop_len, name, name_end))
        } else {
            if pos + 13 > b.len() { return None; }
            let end_off = u32::from_le_bytes(b[pos..pos + 4].try_into().ok()?) as u64;
            let num_props = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().ok()?) as u64;
            let prop_len = u32::from_le_bytes(b[pos + 8..pos + 12].try_into().ok()?) as u64;
            let name_len = b[pos + 12] as usize;
            if end_off == 0 { return Some((0, 0, 0, String::new(), pos + 13)); }
            let name_end = pos + 13 + name_len;
            let name = String::from_utf8_lossy(b.get(pos + 13..name_end)?).into_owned();
            Some((end_off, num_props, prop_len, name, name_end))
        }
    }

    fn read_f64_array(b: &[u8], off: usize) -> Option<Vec<f64>> {
        if *b.get(off)? != b'd' { return None; }
        let count = u32::from_le_bytes(b.get(off + 1..off + 5)?.try_into().ok()?) as usize;
        let enc = u32::from_le_bytes(b.get(off + 5..off + 9)?.try_into().ok()?);
        let clen = u32::from_le_bytes(b.get(off + 9..off + 13)?.try_into().ok()?) as usize;
        let start = off + 13;
        let owned;
        let raw: &[u8] = if enc == 0 {
            b.get(start..start + count * 8)?
        } else if enc == 1 {
            owned = crate::zlib_decompress(b.get(start..start + clen)?, count * 8 + 64).ok()?;
            &owned
        } else {
            return None;
        };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let p = i * 8;
            out.push(f64::from_le_bytes(raw.get(p..p + 8)?.try_into().ok()?));
        }
        Some(out)
    }

    fn read_i32_array(b: &[u8], off: usize) -> Option<Vec<i32>> {
        if *b.get(off)? != b'i' { return None; }
        let count = u32::from_le_bytes(b.get(off + 1..off + 5)?.try_into().ok()?) as usize;
        let enc = u32::from_le_bytes(b.get(off + 5..off + 9)?.try_into().ok()?);
        let clen = u32::from_le_bytes(b.get(off + 9..off + 13)?.try_into().ok()?) as usize;
        let start = off + 13;
        let owned;
        let raw: &[u8] = if enc == 0 {
            b.get(start..start + count * 4)?
        } else if enc == 1 {
            owned = crate::zlib_decompress(b.get(start..start + clen)?, count * 4 + 64).ok()?;
            &owned
        } else {
            return None;
        };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let p = i * 4;
            out.push(i32::from_le_bytes(raw.get(p..p + 4)?.try_into().ok()?));
        }
        Some(out)
    }

    fn parse_geometry(b: &[u8], child_start: usize, end_off: usize, name: String, is_v75: bool) -> Option<Mesh> {
        let mut pos = child_start;
        let mut verts_flat: Vec<f64> = Vec::new();
        let mut poly_idx: Vec<i32> = Vec::new();
        while pos < end_off {
            let (cend, _np, _pl, cname, cprops) = read_node_hdr(b, pos, is_v75)?;
            if cend == 0 { break; }
            if cname == "Vertices" {
                if let Some(arr) = read_f64_array(b, cprops) {
                    verts_flat = arr;
                }
            } else if cname == "PolygonVertexIndex" {
                if let Some(arr) = read_i32_array(b, cprops) {
                    poly_idx = arr;
                }
            }
            pos = cend as usize;
        }
        if verts_flat.len() < 9 || poly_idx.is_empty() { return None; }
        let verts: Vec<[f64; 3]> = verts_flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let mut faces = Vec::new();
        let mut cur = Vec::new();
        for idx in poly_idx {
            if idx < 0 {
                let real = (!idx) as usize;
                if real < verts.len() { cur.push(real as u32); }
                if cur.len() >= 3 {
                    faces.push(Face { vertices: std::mem::take(&mut cur), material_index: 0, smooth: false });
                } else {
                    cur.clear();
                }
            } else {
                let real = idx as usize;
                if real < verts.len() { cur.push(real as u32); }
            }
        }
        Some(Mesh::new(name, verts, faces))
    }

    let mut meshes = Vec::new();
    let mut pos = 27usize;
    while pos < bytes.len() {
        let Some((end_off, _np, prop_len, name, props_pos)) = read_node_hdr(bytes, pos, is_v75) else { break };
        if end_off == 0 { break; }
        let child_start = props_pos + prop_len as usize;
        if name == "Objects" {
            let mut op = child_start;
            while op < end_off as usize {
                let Some((oend, onp, opl, oname, oprops)) = read_node_hdr(bytes, op, is_v75) else { break };
                if oend == 0 { break; }
                if oname == "Geometry" && onp >= 2 {
                    // Property 0 is I64 id ('L' + 8 bytes), Property 1 is 'S' name
                    let mut gname = "FbxMesh".to_string();
                    let mut p = oprops;
                    if bytes.get(p) == Some(&b'L') {
                        p += 9;
                        if bytes.get(p) == Some(&b'S') {
                            p += 1;
                            if let Some(s) = read_str(bytes, &mut p) {
                                if !s.is_empty() { gname = s; }
                            }
                        }
                    }
                    let g_child = oprops + opl as usize;
                    if let Some(m) = parse_geometry(bytes, g_child, oend as usize, gname, is_v75) {
                        meshes.push(m);
                    }
                }
                op = oend as usize;
            }
        }
        pos = end_off as usize;
    }
    if meshes.is_empty() {
        return Err(AetherError::ParseError("No uncompressed Geometry meshes found in FBX binary".into()));
    }
    Ok(meshes)
}

/// Export a mesh + hierarchical `Armature` + skin weights as an Autodesk FBX 7.4 Binary file
/// (`LimbNode` skeleton + `Deformer` `Skin` / `Cluster` nodes), readable directly by
/// Blender 5.2.2 LTS `bpy.ops.import_scene.fbx` with zero C/unsafe code.
pub fn export_skinned_fbx_binary(
    mesh_name: &str,
    mesh: &Mesh,
    armature: &aether_rigging::Armature,
    weights: &aether_rigging::SkinWeights,
) -> Vec<u8> {
    write_skin(mesh_name, mesh, armature, weights, None, &[],None)
}

/// Animate a LimbNode in parent-local coordinates (absolute translations and XYZ degrees, 24 fps).
pub fn export_animated_bone_fbx_binary(
    mesh_name: &str,
    mesh: &Mesh,
    armature: &aether_rigging::Armature,
    weights: &aether_rigging::SkinWeights,
    bone: &str,
    translations: &[(f64, [f64; 3])],
    rotations: &[(f64, [f64; 3])],
) -> Result<Vec<u8>, aether_core::AetherError> {
    export_fbx_bone_tracks(mesh_name,mesh,armature,weights,&[BoneTrack{bone,translations,rotations}])
}

pub struct BoneTrack<'a> {
    pub bone:&'a str,
    pub translations:&'a [(f64,[f64;3])],
    pub rotations:&'a [(f64,[f64;3])],
}

/// Simultaneous absolute local T/R/S keys (degrees; frame 1 is time zero).
pub struct BoneTrsTrack<'a> {
    pub bone:&'a str,
    pub translations:&'a [(f64,[f64;3])],
    pub rotations:&'a [(f64,[f64;3])],
    pub scales:&'a [(f64,[f64;3])],
}

/// One stack, one layer and independent XYZ curves per limb, in parent space at 24 fps.
pub fn export_fbx_bone_tracks(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,tracks:&[BoneTrack<'_>])->Result<Vec<u8>,aether_core::AetherError>{
    export_fbx_rig(mesh_name,mesh,armature,weights,tracks,&[])
}

/// Rest-axis corrections in XYZ degrees, indexed by bone.
pub fn export_fbx_rig(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,tracks:&[BoneTrack<'_>],axes:&[([f64;3],[f64;3])])->Result<Vec<u8>,aether_core::AetherError>{
    let tracks:Vec<_>=tracks.iter().map(|t|BoneTrsTrack{bone:t.bone,translations:t.translations,rotations:t.rotations,scales:&[]}).collect();
    export_fbx_rig_trs(mesh_name,mesh,armature,weights,&tracks,axes)
}

pub fn export_fbx_rig_trs(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,tracks:&[BoneTrsTrack<'_>],axes:&[([f64;3],[f64;3])])->Result<Vec<u8>,aether_core::AetherError>{
    export_fbx_rig_motion(mesh_name,mesh,armature,weights,tracks,axes,&[])
}
/// Shape weights are fractions (1 = full relative delta); authored FBX channels store percentages.
pub struct MorphTrack<'a>{pub shape:&'a str,pub keys:&'a [(f64,f64)]}
pub fn export_fbx_rig_motion(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,tracks:&[BoneTrsTrack<'_>],axes:&[([f64;3],[f64;3])],
    morphs:&[MorphTrack<'_>])->Result<Vec<u8>,aether_core::AetherError>{
    export_rig_impl(mesh_name,mesh,armature,weights,tracks,axes,morphs,None)
}
use crate::usda::advanced::{JointTrs,RigSamples,Matrix,world_matrices};
struct OrientedBind{local:JointTrs,euler:[f64;3],bind:Matrix,inverse_bind:Matrix}
fn euler_xyz(q:JointTrs)->Result<[f64;3],aether_core::AetherError>{
    let r=JointTrs{scale:[1.;3],..q}.matrix()?;
    let sy=(-r[2][0]).clamp(-1.,1.);
    let y=sy.asin();
    let (x,z)=if sy.abs()<1.-1e-12{(r[2][1].atan2(r[2][2]),r[1][0].atan2(r[0][0]))}
    else{((-r[1][2]).atan2(r[1][1]),0.)};
    Ok([x.to_degrees(),y.to_degrees(),z.to_degrees()])
}
fn flatten_matrix(m:Matrix)->[f64;16]{std::array::from_fn(|k|m[k%4][k/4])}
/// Serialize arbitrary parent-local rigid rest orientations, normalized skin and authored absolute TRS keys.
/// FBX keys use euler XYZ; rotation interpolation between sampled keys is Euler, not quaternion slerp.
/// The mesh bind space is the common armature coordinate space (geometry transform = identity).
pub fn export_fbx_oriented_rig_motion(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,samples:&RigSamples)->Result<Vec<u8>,aether_core::AetherError>{
    let bad=||aether_core::AetherError::InvalidInput("Invalid oriented FBX rig inputs".into());
    let n=armature.bones.len();let harmonize=|mut a:[f64;3],b:[f64;3]|{
        for j in 0..3{a[j]+=360.*((b[j]-a[j])/360.).round();}a};
    if samples.rest.len()!=n||samples.frames.is_empty()||samples.rest.iter().any(|r|r.scale!=[1.;3])
        ||samples.frames.windows(2).any(|p|p[0].frame>=p[1].frame)
        ||samples.frames.iter().any(|f|f.joints.len()!=n||f.blend_weights.len()!=mesh.shape_keys.len()){return Err(bad());}
    let world=world_matrices(armature,&samples.rest.iter().map(|r|r.matrix()).collect::<Result<Vec<_>,_>>()?)?;
    let mut rest=Vec::with_capacity(n);
    let mut trans=vec![vec![];n];let mut rotations=vec![vec![];n];let mut scales=vec![vec![];n];
    for (i,&r) in samples.rest.iter().enumerate(){
        let inverse=aether_math::Mat4{m:world[i]}.inverse_affine().ok_or_else(bad)?.m;
        rest.push(OrientedBind{local:r,euler:euler_xyz(r)?,bind:world[i],inverse_bind:inverse});
        let mut last=rest[i].euler;
        for f in &samples.frames{let j=f.joints[i];j.matrix()?;
            let a=harmonize(euler_xyz(j)?,last);last=a;
            trans[i].push((f64::from(f.frame),j.translation));rotations[i].push((f64::from(f.frame),a));scales[i].push((f64::from(f.frame),j.scale));
        }
    }
    let tracks=(0..n).map(|i|BoneTrsTrack{bone:&armature.bones[i].name,translations:&trans[i],rotations:&rotations[i],scales:&scales[i]}).collect::<Vec<_>>();
    let morphs=(0..mesh.shape_keys.len()).map(|i|samples.frames.iter().map(|f|(f64::from(f.frame),f64::from(f.blend_weights[i]))).collect::<Vec<_>>()).collect::<Vec<_>>();
    let morph_tracks=morphs.iter().zip(&mesh.shape_keys).map(|(keys,shape)|MorphTrack{shape:&shape.name,keys}).collect::<Vec<_>>();
    export_rig_impl(mesh_name,mesh,armature,weights,&tracks,&[],&morph_tracks,Some(&rest))
}
fn export_rig_impl(mesh_name:&str,mesh:&Mesh,armature:&aether_rigging::Armature,
    weights:&aether_rigging::SkinWeights,tracks:&[BoneTrsTrack<'_>],axes:&[([f64;3],[f64;3])],
    morphs:&[MorphTrack<'_>],rest:Option<&[OrientedBind]>)->Result<Vec<u8>,aether_core::AetherError>{
    let bad=||aether_core::AetherError::InvalidInput("Unknown or duplicate bone, or invalid FBX keys".into());
    if (tracks.is_empty() && morphs.is_empty()) || (!axes.is_empty() && axes.len()!=armature.bones.len())
        || axes.iter().any(|(a,b)|a.iter().chain(b).any(|x|!x.is_finite()))
        || mesh.shape_keys.iter().any(|k|k.offsets.len()!=mesh.vertices.len() || !k.value.is_finite() || k.offsets.iter().flatten().any(|x|!x.is_finite()))
        || (!mesh.material_slots.is_empty() && mesh.faces.iter().any(|f| f.material_index as usize>=mesh.material_slots.len())) {return Err(bad());}
    let mut seen=std::collections::BTreeSet::new();
    let mut channels=Vec::new();
    let mut targets=Vec::new();
    for track in tracks {
        let index=armature.bones.iter().position(|b|b.name==track.bone).ok_or_else(bad)?;
        if !seen.insert(index) || (track.translations.is_empty() && track.rotations.is_empty() && track.scales.is_empty()){return Err(bad());}
        for (name,property,keys) in [("T","Lcl Translation",track.translations),("R","Lcl Rotation",track.rotations),("S","Lcl Scaling",track.scales)] {
            if keys.is_empty(){continue;}
            if keys.windows(2).any(|p|p[0].0>=p[1].0) ||
                keys.iter().any(|(t,v)| !t.is_finite() || v.iter().any(|x|!(*x as f32).is_finite())){return Err(bad());}
            let id=5_000_000+channels.len() as i64*16;
            channels.push((name,property,id,keys,if name=="S"{[1.;3]}else{[0.;3]}));
            targets.push(3_000_000+index as i64*3);
        }
    }
    if armature.bones.len()>4096 || mesh.shape_keys.len()>4096 || mesh.material_slots.len()>4096 ||
        mesh.vertices.iter().flatten().any(|x|!x.is_finite()) || mesh.faces.iter().any(|f| f.vertices.len()<3 || f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len())) ||
        armature.bones.iter().enumerate().any(|(i,b)|armature.bone_index(&b.name)!=Some(i)||b.head_rest.iter().chain(&b.tail_rest).any(|x|!x.is_finite())||
            b.parent.as_ref().is_some_and(|p|armature.bone_index(p).map_or(true,|j|j>=i))) {return Err(bad());}
    let mut shapes=std::collections::BTreeSet::new();
    let mut morph_keys=Vec::new();
    for t in morphs{
        let j=mesh.shape_keys.iter().position(|k|k.name==t.shape).ok_or_else(bad)?;
        if !shapes.insert(j) || t.keys.is_empty() || t.keys.windows(2).any(|p|p[0].0>=p[1].0)
          || t.keys.iter().any(|(f,w)|!f.is_finite()||!((*w*100.) as f32).is_finite()){return Err(bad());}
        let k=t.keys.iter().map(|(f,w)|(*f,[100. * *w,0.,0.])).collect::<Vec<_>>();
        morph_keys.push((j,k));
    }
    for (j,keys) in &morph_keys{
        let id=5_000_000+channels.len() as i64*16;
        channels.push(("DeformPercent","DeformPercent",id,keys.as_slice(),[0.;3]));
        targets.push(10_000_000+mesh.material_slots.len() as i64+*j as i64*3+1);
    }
    rig_layers::validate(mesh)?;
    let weights=crate::usda::advanced::normalized_skin(weights,armature.bones.len(),mesh.vertices.len())?;
    Ok(write_skin(mesh_name,mesh,armature,&weights,Some((&targets,&channels)),axes,rest))
}

fn write_skin(
    mesh_name: &str,
    mesh: &Mesh,
    armature: &aether_rigging::Armature,
    weights: &aether_rigging::SkinWeights,
    animation: Option<(&[i64], &[Channel<'_>])>,
    axes:&[([f64;3],[f64;3])],
    rest:Option<&[OrientedBind]>,
) -> Vec<u8> {
    let fps = 24.0;
    let end = animation.into_iter().flat_map(|(_, channels)| channels)
        .filter_map(|c| c.3.last()).map(|k| k.0).fold(1., f64::max);
    let t_stop = ((end - 1.) / fps * 46_186_158_000.).round() as i64;
    let t_start = 0;
    let mut out = Vec::with_capacity(8192);
    out.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    push_u32(&mut out, 7400);

    write_node(&mut out, "FBXHeaderExtension", &[], true, |o| {
        write_node(o, "FBXHeaderVersion", &[FbxProp::I32(1003)], false, |_| {});
        write_node(o, "FBXVersion", &[FbxProp::I32(7400)], false, |_| {});
    });

    write_node(&mut out, "GlobalSettings", &[], true, |o| {
        write_node(o, "Version", &[FbxProp::I32(1000)], false, |_| {});
        write_node(o, "Properties70", &[], true, |p| {
            write_node(p, "P", &[FbxProp::Str("UpAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(2)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UpAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(if rest.is_some(){-1}else{1})], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UnitScaleFactor"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(100.0)], false, |_| {});
            if animation.is_some() {
                write_node(p, "P", &[FbxProp::Str("TimeMode"), FbxProp::Str("enum"), FbxProp::Str(""), FbxProp::Str(""), FbxProp::I32(11)], false, |_| {});
                write_node(p, "P", &[FbxProp::Str("CustomFrameRate"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(fps)], false, |_| {});
                write_node(p, "P", &[FbxProp::Str("TimeSpanStart"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_start)], false, |_| {});
                write_node(p, "P", &[FbxProp::Str("TimeSpanStop"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_stop)], false, |_| {});
            }
        });
    });

    let geom_id = 1_000_000_i64;
    let model_id = 1_000_001_i64;
    let skin_id = 2_000_000_i64;
    let mat_id=10_000_000i64;
    let shape_id=mat_id+mesh.material_slots.len() as i64;


    write_node(&mut out, "Objects", &[], true, |o| {
        let g_name = fbx_name(mesh_name, "Geometry");
        let m_name = fbx_name(mesh_name, "Model");
        let mut verts_flat = Vec::with_capacity(mesh.vertices.len() * 3);
        for v in &mesh.vertices {
            verts_flat.push(v[0]);
            verts_flat.push(v[1]);
            verts_flat.push(v[2]);
        }
        let mut poly_idx = Vec::with_capacity(mesh.faces.len() * 4);
        for f in &mesh.faces {
            if f.vertices.len() < 3 { continue; }
            for (k, &vi) in f.vertices.iter().enumerate() {
                if k + 1 == f.vertices.len() {
                    poly_idx.push(!(vi as i32));
                } else {
                    poly_idx.push(vi as i32);
                }
            }
        }
        write_node(o, "Geometry", &[FbxProp::I64(geom_id), FbxProp::RawStr(&g_name), FbxProp::Str("Mesh")], true, |g| {
            write_node(g, "Vertices", &[FbxProp::F64Arr(&verts_flat)], false, |_| {});
            write_node(g, "PolygonVertexIndex", &[FbxProp::I32Arr(&poly_idx)], false, |_| {});
            if !mesh.material_slots.is_empty(){
                let slots:Vec<_>=mesh.faces.iter().map(|f|f.material_index as i32).collect();
                write_node(g,"LayerElementMaterial",&[FbxProp::I32(0)],true,|l|{
                    write_node(l,"Version",&[FbxProp::I32(101)],false,|_|{});
                    write_node(l,"Name",&[FbxProp::Str("")],false,|_|{});
                    write_node(l,"MappingInformationType",&[FbxProp::Str("ByPolygon")],false,|_|{});
                    write_node(l,"ReferenceInformationType",&[FbxProp::Str("IndexToDirect")],false,|_|{});
                    write_node(l,"Materials",&[FbxProp::I32Arr(&slots)],false,|_|{});
                });
            }
            rig_layers::write(g,mesh);
            write_node(g, "GeometryVersion", &[FbxProp::I32(124)], false, |_| {});
        });
        write_node(o, "Model", &[FbxProp::I64(model_id), FbxProp::RawStr(&m_name), FbxProp::Str("Mesh")], true, |m| {
            write_node(m, "Version", &[FbxProp::I32(232)], false, |_| {});
            write_node(m, "Shading", &[FbxProp::I32(1)], false, |_| {});
            write_node(m, "Culling", &[FbxProp::Str("CullingOff")], false, |_| {});
        });

        for (i,name) in mesh.material_slots.iter().enumerate(){
            write_node(o,"Material",&[FbxProp::I64(mat_id+i as i64),FbxProp::RawStr(&fbx_name(name,"Material")),FbxProp::Str("")],true,|m|{
                write_node(m,"Version",&[FbxProp::I32(102)],false,|_|{});
                write_node(m,"ShadingModel",&[FbxProp::Str("phong")],false,|_|{});
            });
        }
        for (i,k) in mesh.shape_keys.iter().enumerate(){
            let id=shape_id+i as i64*3;
            let ids:Vec<_>=(0..k.offsets.len() as i32).collect();
            let deltas:Vec<_>=k.offsets.iter().flatten().copied().collect();
            write_node(o,"Geometry",&[FbxProp::I64(id),FbxProp::RawStr(&fbx_name(&k.name,"Geometry")),FbxProp::Str("Shape")],true,|g|{
                write_node(g,"Version",&[FbxProp::I32(100)],false,|_|{});
                write_node(g,"Indexes",&[FbxProp::I32Arr(&ids)],false,|_|{});
                write_node(g,"Vertices",&[FbxProp::F64Arr(&deltas)],false,|_|{});
            });
            write_node(o,"Deformer",&[FbxProp::I64(id+1),FbxProp::RawStr(&fbx_name(&k.name,"SubDeformer")),FbxProp::Str("BlendShapeChannel")],true,|g|{
                write_node(g,"Version",&[FbxProp::I32(100)],false,|_|{});
                write_node(g,"DeformPercent",&[FbxProp::F64(k.value as f64*100.)],false,|_|{});
                write_node(g,"FullWeights",&[FbxProp::F64Arr(&[100.])],false,|_|{});
            });
            write_node(o,"Deformer",&[FbxProp::I64(id+2),FbxProp::RawStr(&fbx_name(&k.name,"Deformer")),FbxProp::Str("BlendShape")],true,|g|{
                write_node(g,"Version",&[FbxProp::I32(100)],false,|_|{});
            });
        }
        // Skin deformer
        let s_name = fbx_name("Skin", "Deformer");
        write_node(o, "Deformer", &[FbxProp::I64(skin_id), FbxProp::RawStr(&s_name), FbxProp::Str("Skin")], true, |d| {
            write_node(d, "Version", &[FbxProp::I32(101)], false, |_| {});
            write_node(d, "Link_DeformAcuracy", &[FbxProp::F64(50.0)], false, |_| {});
        });

        // LimbNode bones + NodeAttribute + Cluster deformers
        for (bi, b) in armature.bones.iter().enumerate() {
            let bone_model_id = 3_000_000_i64 + bi as i64 * 3;
            let bone_attr_id = bone_model_id + 1;
            let cluster_id = bone_model_id + 2;
            let parent_head = b.parent.as_deref()
                .and_then(|pn| armature.bones.iter().find(|x| x.name == pn))
                .map(|p| p.head_rest)
                .unwrap_or([0.0; 3]);
            let rel = [
                b.head_rest[0] - parent_head[0],
                b.head_rest[1] - parent_head[1],
                b.head_rest[2] - parent_head[2],
            ];
            let bind=rest.map(|r|&r[bi]);
            let rel=bind.map_or(rel,|b|b.local.translation);
            let ba_name = fbx_name(&b.name, "NodeAttribute");
            write_node(o, "NodeAttribute", &[FbxProp::I64(bone_attr_id), FbxProp::RawStr(&ba_name), FbxProp::Str("LimbNode")], true, |na| {
                write_node(na, "TypeFlags", &[FbxProp::Str("Skeleton")], false, |_| {});
            });
            let bm_name = fbx_name(&b.name, "Model");
            write_node(o, "Model", &[FbxProp::I64(bone_model_id), FbxProp::RawStr(&bm_name), FbxProp::Str("LimbNode")], true, |bm| {
                write_node(bm, "Version", &[FbxProp::I32(232)], false, |_| {});
                write_node(bm, "Properties70", &[], true, |p70| {
                    if let Some(bind)=bind{
                        write_node(p70,"P",&[FbxProp::Str("InheritType"),FbxProp::Str("enum"),FbxProp::Str(""),FbxProp::Str(""),FbxProp::I32(1)],false,|_|{});
                        write_node(p70,"P",&[FbxProp::Str("Lcl Rotation"),FbxProp::Str("Lcl Rotation"),FbxProp::Str(""),FbxProp::Str("A"),
                            FbxProp::F64(bind.euler[0]),FbxProp::F64(bind.euler[1]),FbxProp::F64(bind.euler[2])],false,|_|{});
                    }
                    if let Some(&(pre,post))=axes.get(bi){
                        write_node(p70,"P",&[FbxProp::Str("RotationActive"),FbxProp::Str("bool"),FbxProp::Str(""),FbxProp::Str(""),FbxProp::I32(1)],false,|_|{});
                        for (name,[x,y,z]) in [("PreRotation",pre),("PostRotation",post)]{
                            write_node(p70,"P",&[FbxProp::Str(name),FbxProp::Str("Vector3D"),FbxProp::Str("Vector"),FbxProp::Str(""),FbxProp::F64(x),FbxProp::F64(y),FbxProp::F64(z)],false,|_|{});
                        }
                    }
                    write_node(
                        p70,
                        "P",
                        &[
                            FbxProp::Str("Lcl Translation"),
                            FbxProp::Str("Lcl Translation"),
                            FbxProp::Str(""),
                            FbxProp::Str("A"),
                            FbxProp::F64(rel[0]),
                            FbxProp::F64(rel[1]),
                            FbxProp::F64(rel[2]),
                        ],
                        false,
                        |_| {},
                    );
                });
            });

            // Cluster mapping vertices -> weights for this bone
            let mut idxs = Vec::<i32>::new();
            let mut ws = Vec::<f64>::new();
            for (vi, infs) in weights.vertex_influences.iter().enumerate() {
                if let Some(&(_, w)) = infs.iter().find(|&&(idx, _)| idx == bi) {
                    if w > 0. {
                        idxs.push(vi as i32);
                        ws.push(w as f64);
                    }
                }
            }
            let mesh_to_bone: [f64; 16] = [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                -b.head_rest[0], -b.head_rest[1], -b.head_rest[2], 1.0,
            ];
            let link_mat: [f64; 16] = [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                b.head_rest[0], b.head_rest[1], b.head_rest[2], 1.0,
            ];
            let mesh_to_bone=bind.map_or(mesh_to_bone,|b|flatten_matrix(b.inverse_bind));
            let link_mat=bind.map_or(link_mat,|b|flatten_matrix(b.bind));
            let c_name = fbx_name(&b.name, "SubDeformer");
            write_node(o, "Deformer", &[FbxProp::I64(cluster_id), FbxProp::RawStr(&c_name), FbxProp::Str("Cluster")], true, |c| {
                write_node(c, "Version", &[FbxProp::I32(100)], false, |_| {});
                if !idxs.is_empty() {
                    write_node(c, "Indexes", &[FbxProp::I32Arr(&idxs)], false, |_| {});
                    write_node(c, "Weights", &[FbxProp::F64Arr(&ws)], false, |_| {});
                }
                write_node(c, "Transform", &[FbxProp::F64Arr(&mesh_to_bone)], false, |_| {});
                write_node(c, "TransformLink", &[FbxProp::F64Arr(&link_mat)], false, |_| {});
            });
        }
        if let Some((_, channels)) = animation {
            write_animation(o, channels, fps, t_stop);
        }
    });

    write_node(&mut out, "Connections", &[], true, |o| {
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(model_id), FbxProp::I64(0)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(geom_id), FbxProp::I64(model_id)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(skin_id), FbxProp::I64(geom_id)], false, |_| {});
        for i in 0..mesh.material_slots.len() as i64{
            write_node(o,"C",&[FbxProp::Str("OO"),FbxProp::I64(mat_id+i),FbxProp::I64(model_id)],false,|_|{});
        }
        for i in 0..mesh.shape_keys.len() as i64{
            let id=shape_id+i*3;
            for (child,parent) in [(id,id+1),(id+1,id+2),(id+2,geom_id)]{
                write_node(o,"C",&[FbxProp::Str("OO"),FbxProp::I64(child),FbxProp::I64(parent)],false,|_|{});
            }
        }
        for (bi, b) in armature.bones.iter().enumerate() {
            let bone_model_id = 3_000_000_i64 + bi as i64 * 3;
            let bone_attr_id = bone_model_id + 1;
            let cluster_id = bone_model_id + 2;
            let parent_id = b.parent.as_deref()
                .and_then(|pn| armature.bones.iter().position(|x| x.name == pn))
                .map(|pi| 3_000_000_i64 + pi as i64 * 3)
                .unwrap_or(0);
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(bone_model_id), FbxProp::I64(parent_id)], false, |_| {});
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(bone_attr_id), FbxProp::I64(bone_model_id)], false, |_| {});
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(cluster_id), FbxProp::I64(skin_id)], false, |_| {});
            write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(bone_model_id), FbxProp::I64(cluster_id)], false, |_| {});
        }
        if let Some((targets, channels)) = animation {
            connect_animation(o, channels, targets);
        }
    });

    out.extend_from_slice(&[0u8; 13]);
    out
}

/// Export a mesh with `Lcl Translation` keyframes (`AnimationStack`, `AnimationLayer`,
/// `AnimationCurveNode`, `AnimationCurve`) as Autodesk FBX 7.4 Binary (`fps` ticks per second),
/// readable directly by Blender 5.2.2 LTS `bpy.ops.import_scene.fbx`.
/// Each keyframe is `(frame_1based, [x, y, z])`.
pub fn export_animated_fbx_binary(
    mesh_name: &str,
    mesh: &Mesh,
    fps: f64,
    keyframes: &[(f64, [f64; 3])],
) -> Vec<u8> {
    const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;
    let fps = if fps > 0.0 { fps } else { 24.0 };
    let mut out = Vec::with_capacity(8192);
    out.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    push_u32(&mut out, 7400);

    write_node(&mut out, "FBXHeaderExtension", &[], true, |o| {
        write_node(o, "FBXHeaderVersion", &[FbxProp::I32(1003)], false, |_| {});
        write_node(o, "FBXVersion", &[FbxProp::I32(7400)], false, |_| {});
    });

    let t_start = keyframes.first().map(|k| ((k.0 - 1.0) / fps * FBX_TICKS_PER_SEC) as i64).unwrap_or(0);
    let t_stop = keyframes.last().map(|k| ((k.0 - 1.0) / fps * FBX_TICKS_PER_SEC) as i64).unwrap_or(FBX_TICKS_PER_SEC as i64);

    write_node(&mut out, "GlobalSettings", &[], true, |o| {
        write_node(o, "Version", &[FbxProp::I32(1000)], false, |_| {});
        write_node(o, "Properties70", &[], true, |p| {
            write_node(p, "P", &[FbxProp::Str("UpAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(2)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UpAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UnitScaleFactor"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(100.0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeMode"), FbxProp::Str("enum"), FbxProp::Str(""), FbxProp::Str(""), FbxProp::I32(11)], false, |_| {}); // eFrames24
            write_node(p, "P", &[FbxProp::Str("CustomFrameRate"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(fps)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeSpanStart"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_start)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeSpanStop"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_stop)], false, |_| {});
        });
    });

    let geom_id = 1_000_000_i64;
    let model_id = 1_000_001_i64;
    let stack_id = 4_000_000_i64;
    let layer_id = 4_000_001_i64;
    let cnode_id = 4_000_002_i64;
    let curve_ids = [4_000_010_i64, 4_000_011_i64, 4_000_012_i64];

    let times: Vec<i64> = keyframes.iter().map(|k| ((k.0 - 1.0) / fps * FBX_TICKS_PER_SEC).round() as i64).collect();
    let n_k = keyframes.len();
    let flags = vec![24836i32; 1]; // eInterpolationLinear + tangent mode constant
    let attr_data = [0.0f32, 0.0, 0.0, 0.0];
    let ref_cnt = vec![n_k as i32; 1];

    write_node(&mut out, "Objects", &[], true, |o| {
        let g_name = fbx_name(mesh_name, "Geometry");
        let m_name = fbx_name(mesh_name, "Model");
        let verts_flat: Vec<f64> = mesh.vertices.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
        let mut poly_idx = Vec::with_capacity(mesh.faces.len() * 4);
        for f in &mesh.faces {
            if f.vertices.len() < 3 { continue; }
            for (k, &vi) in f.vertices.iter().enumerate() {
                poly_idx.push(if k + 1 == f.vertices.len() { !(vi as i32) } else { vi as i32 });
            }
        }
        write_node(o, "Geometry", &[FbxProp::I64(geom_id), FbxProp::RawStr(&g_name), FbxProp::Str("Mesh")], true, |g| {
            write_node(g, "Vertices", &[FbxProp::F64Arr(&verts_flat)], false, |_| {});
            write_node(g, "PolygonVertexIndex", &[FbxProp::I32Arr(&poly_idx)], false, |_| {});
            write_node(g, "GeometryVersion", &[FbxProp::I32(124)], false, |_| {});
        });
        let init_loc = keyframes.first().map(|k| k.1).unwrap_or([0.0; 3]);
        write_node(o, "Model", &[FbxProp::I64(model_id), FbxProp::RawStr(&m_name), FbxProp::Str("Mesh")], true, |m| {
            write_node(m, "Version", &[FbxProp::I32(232)], false, |_| {});
            write_node(m, "Properties70", &[], true, |p70| {
                write_node(p70, "P", &[FbxProp::Str("Lcl Translation"), FbxProp::Str("Lcl Translation"), FbxProp::Str(""), FbxProp::Str("A+"), FbxProp::F64(init_loc[0]), FbxProp::F64(init_loc[1]), FbxProp::F64(init_loc[2])], false, |_| {});
            });
            write_node(m, "Shading", &[FbxProp::I32(1)], false, |_| {});
            write_node(m, "Culling", &[FbxProp::Str("CullingOff")], false, |_| {});
        });

        let st_name = fbx_name("Take 001", "AnimStack");
        write_node(o, "AnimationStack", &[FbxProp::I64(stack_id), FbxProp::RawStr(&st_name), FbxProp::Str("")], true, |s| {
            write_node(s, "Properties70", &[], true, |p70| {
                write_node(p70, "P", &[FbxProp::Str("LocalStop"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_stop)], false, |_| {});
                write_node(p70, "P", &[FbxProp::Str("ReferenceStop"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_stop)], false, |_| {});
            });
        });
        let ly_name = fbx_name("BaseLayer", "AnimLayer");
        write_node(o, "AnimationLayer", &[FbxProp::I64(layer_id), FbxProp::RawStr(&ly_name), FbxProp::Str("")], false, |_| {});
        let cn_name = fbx_name("T", "AnimCurveNode");
        write_node(o, "AnimationCurveNode", &[FbxProp::I64(cnode_id), FbxProp::RawStr(&cn_name), FbxProp::Str("")], true, |cn| {
            write_node(cn, "Properties70", &[], true, |p70| {
                write_node(p70, "P", &[FbxProp::Str("d|X"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::Str("A"), FbxProp::F64(init_loc[0])], false, |_| {});
                write_node(p70, "P", &[FbxProp::Str("d|Y"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::Str("A"), FbxProp::F64(init_loc[1])], false, |_| {});
                write_node(p70, "P", &[FbxProp::Str("d|Z"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::Str("A"), FbxProp::F64(init_loc[2])], false, |_| {});
            });
        });

        for axis in 0..3usize {
            let vals: Vec<f32> = keyframes.iter().map(|k| k.1[axis] as f32).collect();
            let cv_name = fbx_name("", "AnimCurve");
            write_node(o, "AnimationCurve", &[FbxProp::I64(curve_ids[axis]), FbxProp::RawStr(&cv_name), FbxProp::Str("")], true, |cv| {
                write_node(cv, "Default", &[FbxProp::F64(init_loc[axis])], false, |_| {});
                write_node(cv, "KeyVer", &[FbxProp::I32(4008)], false, |_| {});
                write_node(cv, "KeyTime", &[FbxProp::I64Arr(&times)], false, |_| {});
                write_node(cv, "KeyValueFloat", &[FbxProp::F32Arr(&vals)], false, |_| {});
                write_node(cv, "KeyAttrFlags", &[FbxProp::I32Arr(&flags)], false, |_| {});
                write_node(cv, "KeyAttrDataFloat", &[FbxProp::F32Arr(&attr_data)], false, |_| {});
                write_node(cv, "KeyAttrRefCount", &[FbxProp::I32Arr(&ref_cnt)], false, |_| {});
            });
        }
    });

    write_node(&mut out, "Connections", &[], true, |o| {
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(model_id), FbxProp::I64(0)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(geom_id), FbxProp::I64(model_id)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(layer_id), FbxProp::I64(stack_id)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(cnode_id), FbxProp::I64(layer_id)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OP"), FbxProp::I64(cnode_id), FbxProp::I64(model_id), FbxProp::Str("Lcl Translation")], false, |_| {});
        for (axis, chan) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
            write_node(o, "C", &[FbxProp::Str("OP"), FbxProp::I64(curve_ids[axis]), FbxProp::I64(cnode_id), FbxProp::Str(chan)], false, |_| {});
        }
    });

    out.extend_from_slice(&[0u8; 13]);
    out
}

/// Export a mesh with full TRS (`Lcl Translation`, `Lcl Rotation` in degrees XYZ, `Lcl Scaling`)
/// keyframes as Autodesk FBX 7.4 Binary (`fps` ticks per second), directly readable by Blender 5.2.2 LTS.
pub fn export_animated_trs_fbx_binary(
    mesh_name: &str,
    mesh: &Mesh,
    fps: f64,
    loc_keys: &[(f64, [f64; 3])],
    rot_deg_keys: &[(f64, [f64; 3])],
    scale_keys: &[(f64, [f64; 3])],
) -> Vec<u8> {
    const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;
    let fps = if fps > 0.0 { fps } else { 24.0 };
    let mut out = Vec::with_capacity(8192);
    out.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    push_u32(&mut out, 7400);

    let all_frames = loc_keys.iter().chain(rot_deg_keys.iter()).chain(scale_keys.iter()).map(|k| k.0);
    let f_min = all_frames.clone().fold(f64::INFINITY, f64::min);
    let f_max = all_frames.fold(f64::NEG_INFINITY, f64::max);
    let t_start = if f_min.is_finite() { ((f_min - 1.0) / fps * FBX_TICKS_PER_SEC).round() as i64 } else { 0 };
    let t_stop = if f_max.is_finite() { ((f_max - 1.0) / fps * FBX_TICKS_PER_SEC).round() as i64 } else { FBX_TICKS_PER_SEC as i64 };

    write_node(&mut out, "FBXHeaderExtension", &[], true, |o| {
        write_node(o, "FBXHeaderVersion", &[FbxProp::I32(1003)], false, |_| {});
        write_node(o, "FBXVersion", &[FbxProp::I32(7400)], false, |_| {});
    });
    write_node(&mut out, "GlobalSettings", &[], true, |o| {
        write_node(o, "Version", &[FbxProp::I32(1000)], false, |_| {});
        write_node(o, "Properties70", &[], true, |p| {
            write_node(p, "P", &[FbxProp::Str("UpAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(2)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UpAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("FrontAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxis"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CoordAxisSign"), FbxProp::Str("int"), FbxProp::Str("Integer"), FbxProp::Str(""), FbxProp::I32(1)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("UnitScaleFactor"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(100.0)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeMode"), FbxProp::Str("enum"), FbxProp::Str(""), FbxProp::Str(""), FbxProp::I32(11)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("CustomFrameRate"), FbxProp::Str("double"), FbxProp::Str("Number"), FbxProp::Str(""), FbxProp::F64(fps)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeSpanStart"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_start)], false, |_| {});
            write_node(p, "P", &[FbxProp::Str("TimeSpanStop"), FbxProp::Str("KTime"), FbxProp::Str("Time"), FbxProp::Str(""), FbxProp::I64(t_stop)], false, |_| {});
        });
    });

    let geom_id = 1_000_000_i64;
    let model_id = 1_000_001_i64;
    let channels: [Channel; 3] = [
        ("T", "Lcl Translation", 4_100_000, loc_keys, [0.0, 0.0, 0.0]),
        ("R", "Lcl Rotation",    4_200_000, rot_deg_keys, [0.0, 0.0, 0.0]),
        ("S", "Lcl Scaling",     4_300_000, scale_keys, [1.0, 1.0, 1.0]),
    ];

    write_node(&mut out, "Objects", &[], true, |o| {
        let g_name = fbx_name(mesh_name, "Geometry");
        let m_name = fbx_name(mesh_name, "Model");
        let verts_flat: Vec<f64> = mesh.vertices.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
        let mut poly_idx = Vec::with_capacity(mesh.faces.len() * 4);
        for f in &mesh.faces {
            if f.vertices.len() < 3 { continue; }
            for (k, &vi) in f.vertices.iter().enumerate() {
                poly_idx.push(if k + 1 == f.vertices.len() { !(vi as i32) } else { vi as i32 });
            }
        }
        write_node(o, "Geometry", &[FbxProp::I64(geom_id), FbxProp::RawStr(&g_name), FbxProp::Str("Mesh")], true, |g| {
            write_node(g, "Vertices", &[FbxProp::F64Arr(&verts_flat)], false, |_| {});
            write_node(g, "PolygonVertexIndex", &[FbxProp::I32Arr(&poly_idx)], false, |_| {});
            write_node(g, "GeometryVersion", &[FbxProp::I32(124)], false, |_| {});
        });
        let init_t = loc_keys.first().map(|k| k.1).unwrap_or([0.0; 3]);
        let init_r = rot_deg_keys.first().map(|k| k.1).unwrap_or([0.0; 3]);
        let init_s = scale_keys.first().map(|k| k.1).unwrap_or([1.0; 3]);
        write_node(o, "Model", &[FbxProp::I64(model_id), FbxProp::RawStr(&m_name), FbxProp::Str("Mesh")], true, |m| {
            write_node(m, "Version", &[FbxProp::I32(232)], false, |_| {});
            write_node(m, "Properties70", &[], true, |p70| {
                write_node(p70, "P", &[FbxProp::Str("Lcl Translation"), FbxProp::Str("Lcl Translation"), FbxProp::Str(""), FbxProp::Str("A+"), FbxProp::F64(init_t[0]), FbxProp::F64(init_t[1]), FbxProp::F64(init_t[2])], false, |_| {});
                write_node(p70, "P", &[FbxProp::Str("Lcl Rotation"), FbxProp::Str("Lcl Rotation"), FbxProp::Str(""), FbxProp::Str("A+"), FbxProp::F64(init_r[0]), FbxProp::F64(init_r[1]), FbxProp::F64(init_r[2])], false, |_| {});
                write_node(p70, "P", &[FbxProp::Str("Lcl Scaling"), FbxProp::Str("Lcl Scaling"), FbxProp::Str(""), FbxProp::Str("A+"), FbxProp::F64(init_s[0]), FbxProp::F64(init_s[1]), FbxProp::F64(init_s[2])], false, |_| {});
            });
            write_node(m, "Shading", &[FbxProp::I32(1)], false, |_| {});
            write_node(m, "Culling", &[FbxProp::Str("CullingOff")], false, |_| {});
        });

        write_animation(o, &channels, fps, t_stop);
    });

    write_node(&mut out, "Connections", &[], true, |o| {
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(model_id), FbxProp::I64(0)], false, |_| {});
        write_node(o, "C", &[FbxProp::Str("OO"), FbxProp::I64(geom_id), FbxProp::I64(model_id)], false, |_| {});
        connect_animation(o, &channels, &[model_id;3]);
    });

    out.extend_from_slice(&[0u8; 13]);
    out
}

#[cfg(test)]
mod skin_tests {
    use super::*;
    use aether_rigging::{Armature, Bone};

    #[test]
    fn animated_fbx_binary_emits_stack_layer_curves_and_keys() {
        let cube = Mesh::create_box("AnimBox", [1.0, 1.0, 1.0]);
        let fbx = export_animated_fbx_binary("AnimBox", &cube, 24.0, &[
            (1.0, [0.0, 0.0, 0.0]),
            (13.0, [2.0, 0.0, 0.0]),
            (25.0, [2.0, 3.0, 1.0]),
        ]);
        assert_eq!(&fbx[0..20], b"Kaydara FBX Binary  ");
        assert!(fbx.windows(14).any(|s| s == b"AnimationStack"));
        assert!(fbx.windows(18).any(|s| s == b"AnimationCurveNode"));
        assert!(fbx.windows(13).any(|s| s == b"KeyValueFloat"));
    }

    #[test]
    fn skinned_fbx_binary_contains_limbnode_skin_and_cluster() {
        let cyl = Mesh::create_cylinder("ArmFbx", 0.3, 2.0, 8);
        let mut arm = Armature::new("RigFbx");
        arm.add_bone(Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]));
        arm.add_bone(Bone::new("Upper", Some("Root".into()), [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        let w = arm.auto_weights(&cyl);
        let fbx = export_skinned_fbx_binary("ArmFbx", &cyl, &arm, &w);
        assert_eq!(&fbx[0..20], b"Kaydara FBX Binary  ");
        assert!(fbx.windows(8).any(|s| s == b"LimbNode"));
        assert!(fbx.windows(7).any(|s| s == b"Cluster"));
        assert!(fbx.windows(13).any(|s| s == b"TransformLink"));
    }

    #[test]
    fn imports_real_blender_522_zlib_compressed_fbx_sphere() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let p = root.join("tests").join("ref_zlib_sphere_522.fbx");
        if !p.exists() {
            return;
        }
        let data = std::fs::read(&p).unwrap();
        let meshes = import_fbx_binary(&data).unwrap();
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].vertices.len(), 178);
        assert_eq!(meshes[0].faces.len(), 192);
    }
}

type Channel<'a> = (&'a str, &'a str, i64, &'a [(f64, [f64; 3])], [f64; 3]);

fn write_animation(o: &mut Vec<u8>, channels: &[Channel<'_>], fps: f64, t_stop: i64) {
    const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;
    let stack_id = 4_000_000_i64;
    let layer_id = 4_000_001_i64;
    let st_name = fbx_name("Take 001", "AnimStack");
    write_node(
        o,
        "AnimationStack",
        &[
            FbxProp::I64(stack_id),
            FbxProp::RawStr(&st_name),
            FbxProp::Str(""),
        ],
        true,
        |s| {
            write_node(s, "Properties70", &[], true, |p70| {
                write_node(
                    p70,
                    "P",
                    &[
                        FbxProp::Str("LocalStop"),
                        FbxProp::Str("KTime"),
                        FbxProp::Str("Time"),
                        FbxProp::Str(""),
                        FbxProp::I64(t_stop),
                    ],
                    false,
                    |_| {},
                );
                write_node(
                    p70,
                    "P",
                    &[
                        FbxProp::Str("ReferenceStop"),
                        FbxProp::Str("KTime"),
                        FbxProp::Str("Time"),
                        FbxProp::Str(""),
                        FbxProp::I64(t_stop),
                    ],
                    false,
                    |_| {},
                );
            });
        },
    );
    let ly_name = fbx_name("BaseLayer", "AnimLayer");
    write_node(
        o,
        "AnimationLayer",
        &[
            FbxProp::I64(layer_id),
            FbxProp::RawStr(&ly_name),
            FbxProp::Str(""),
        ],
        false,
        |_| {},
    );

    for &(short, _prop, base_id, keys, def) in channels {
        if keys.is_empty() {
            continue;
        }
        let init = keys.first().map(|k| k.1).unwrap_or(def);
        let cn_name = fbx_name(short, "AnimCurveNode");
        write_node(
            o,
            "AnimationCurveNode",
            &[FbxProp::I64(base_id), FbxProp::RawStr(&cn_name), FbxProp::Str("")],
            true,
            |cn| {
                write_node(cn, "Properties70", &[], true, |p70| {
                    let components:&[&str]=if short=="DeformPercent"{&["d|DeformPercent"]}else{&["d|X","d|Y","d|Z"]};
                    for (axis,prop) in components.iter().enumerate(){
                        write_node(p70,"P",&[FbxProp::Str(prop),FbxProp::Str("Number"),FbxProp::Str(""),FbxProp::Str("A"),FbxProp::F64(init[axis])],false,|_|{});
                    }
                });
            },
        );
        let times: Vec<i64> = keys
            .iter()
            .map(|k| ((k.0 - 1.0) / fps * FBX_TICKS_PER_SEC).round() as i64)
            .collect();
        let flags = [24836i32];
        let attr_data = [0.0f32; 4];
        let ref_cnt = [keys.len() as i32];
        for axis in 0..if short=="DeformPercent"{1}else{3} {
            let vals: Vec<f32> = keys.iter().map(|k| k.1[axis] as f32).collect();
            let cv_name = fbx_name("", "AnimCurve");
            write_node(
                o,
                "AnimationCurve",
                &[
                    FbxProp::I64(base_id + 10 + axis as i64),
                    FbxProp::RawStr(&cv_name),
                    FbxProp::Str(""),
                ],
                true,
                |cv| {
                    write_node(cv, "Default", &[FbxProp::F64(init[axis])], false, |_| {});
                    write_node(cv, "KeyVer", &[FbxProp::I32(4008)], false, |_| {});
                    write_node(cv, "KeyTime", &[FbxProp::I64Arr(&times)], false, |_| {});
                    write_node(cv, "KeyValueFloat", &[FbxProp::F32Arr(&vals)], false, |_| {});
                    write_node(cv, "KeyAttrFlags", &[FbxProp::I32Arr(&flags)], false, |_| {});
                    write_node(
                        cv,
                        "KeyAttrDataFloat",
                        &[FbxProp::F32Arr(&attr_data)],
                        false,
                        |_| {},
                    );
                    write_node(cv, "KeyAttrRefCount", &[FbxProp::I32Arr(&ref_cnt)], false, |_| {});
                },
            );
        }
    }
}

fn connect_animation(o: &mut Vec<u8>, channels: &[Channel<'_>], targets: &[i64]) {
    let stack_id = 4_000_000_i64;
    let layer_id = 4_000_001_i64;
    write_node(
        o,
        "C",
        &[FbxProp::Str("OO"), FbxProp::I64(layer_id), FbxProp::I64(stack_id)],
        false,
        |_| {},
    );
    for (&(short, prop, base_id, keys, _def),&model_id) in channels.iter().zip(targets) {
        if keys.is_empty() {
            continue;
        }
        write_node(
            o,
            "C",
            &[FbxProp::Str("OO"), FbxProp::I64(base_id), FbxProp::I64(layer_id)],
            false,
            |_| {},
        );
        write_node(
            o,
            "C",
            &[
                FbxProp::Str("OP"),
                FbxProp::I64(base_id),
                FbxProp::I64(model_id),
                FbxProp::Str(prop),
            ],
            false,
            |_| {},
        );
        let components:&[&str]=if short=="DeformPercent"{&["d|DeformPercent"]}else{&["d|X","d|Y","d|Z"]};
        for (axis, chan) in components.iter().enumerate() {
            write_node(
                o,
                "C",
                &[
                    FbxProp::Str("OP"),
                    FbxProp::I64(base_id + 10 + axis as i64),
                    FbxProp::I64(base_id),
                    FbxProp::Str(chan),
                ],
                false,
                |_| {},
            );
        }
    }
}


#[test]
fn constraint_properties_and_links(){
    use FbxProp::*;
    let mut data=b"Kaydara FBX Binary  \x00\x1a\x00".to_vec();
    push_u32(&mut data,7400);
    write_node(&mut data,"Objects",&[],true,|d|{
        write_node(d,"Constraint",&[I64(10),Str("Aim"),Str("Aim")],true,|d|{
            write_node(d,"Properties70",&[],true,|d|{
                write_node(d,"P",&[Str("Weight"),Str("Number"),Str(""),Str("A"),F64(72.5)],false,|_|{});
                write_node(d,"P",&[Str("Active"),Str("bool"),Str(""),Str(""),I32(0)],false,|_|{});
            });
        });
    });
    write_node(&mut data,"Connections",&[],true,|d|{
        for (i,key) in [(12,"Constrained object"),(13,"Source")] {
            write_node(d,"C",&[Str("OP"),I64(i),I64(10),Str(key)],false,|_|{});
        }
    });
    data.extend([0;13]);
    let scene=crate::import_fbx_scene(&data).unwrap();
    let c=&scene.constraints[0];
    assert_eq!(c.kind,"Aim");
    assert!(!c.active);
    assert_eq!(c.weight,72.5);
    assert_eq!(c.links,[("Constrained object".to_owned(),12),("Source".to_owned(),13)]);
}

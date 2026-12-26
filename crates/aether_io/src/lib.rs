#![forbid(unsafe_code)]
//! Native pure-Rust 3D format importers & exporters modeled on Blender `source/blender/io/`:
//! - Wavefront `.obj` import/export (vertices, n-gon faces, object names)
//! - Binary & ASCII `.stl` export + binary `.stl` import
//! - ASCII `.ply` export/import
//! - Pure-Rust `.blend` mesh/object loader via `aether_dna`

pub mod codex_jpeg;
pub mod alembic;
pub mod alembic_seq;
pub use alembic_seq::{import_alembic_ogawa_sequences, import_alembic_ogawa_xforms, AbcCurveSample, AbcCurveSequence, AbcMeshSequence, AbcPointsSample, AbcPointsSequence, AbcSceneSequences, AbcXformTrack};
pub mod blosc;
mod inline;
pub use inline::{import_csv_points,import_stl_ascii};
pub mod dpx_rgb10;
pub mod exr;
pub mod exr_codec;
pub mod exr_rle;
pub mod exr_tiled;
pub mod exr_deep;
pub use exr_deep::{import_exr_deep, import_exr_deep_multipart, import_exr_subsampled_scanline, DeepChannelData, DeepImage, DeepPart};
pub mod exr_zip;
pub mod fbx;
pub mod fbx_binary;
pub mod fbx_import;
pub mod gltf_import;
pub mod gltf_pbr;
pub mod gltf_skin;
pub mod gltf_tex;
pub mod image_codecs;
pub mod inflate;
pub mod mdd;
pub mod obj_mtl;
pub mod openvdb;
pub mod vdb_dense;
pub mod ogawa_scene;
pub mod pc2;
pub mod svg_freestyle;
pub mod usda;
pub mod usdc;
pub mod usdc_anim;
pub use usdc_anim::{import_usdc_multi_prim_animation, UsdcAnimTrack, UsdcSceneAnimation};
pub mod usdc_ext;
pub mod usdc_composition;
pub use alembic::{export_alembic_scene_with_template, export_alembic_ogawa_with_template, import_alembic_ogawa, import_alembic_ogawa_meshes};
pub use blosc::blosc_decompress;
pub use exr::{export_exr_multilayer_f32, export_exr_rgb_f32, export_exr_rgba_f16, import_exr_rgb_f32, import_exr_rgba_f16};
pub use exr_rle::{export_exr_rgb_f32_rle, import_exr_rgb_f32_rle, rle_compress_exr, rle_decompress_exr};
pub use exr_tiled::{import_exr_tiled_level, import_exr_tiled_levels, import_exr_tiled_rgba, inspect_exr_tiled_header, ExrTiledInfo};
pub use exr_zip::{export_exr_multilayer_f32_zip, export_exr_rgb_f32_zip, import_exr_multilayer_f32_zip, import_exr_multipart_zip, import_exr_rgb_f32_zip, zlib_compress_fixed_lz77};
pub use fbx::export_fbx_ascii_string;
pub use fbx_binary::{export_animated_bone_fbx_binary, export_animated_fbx_binary, export_animated_trs_fbx_binary, export_fbx_binary, export_skinned_fbx_binary, import_fbx_binary};
pub use fbx_import::{evaluate_fbx_constraints, fbx_bone_local_matrix, import_fbx_scene, FbxAnimCurve, FbxBlendShape, FbxBone, FbxCluster, FbxConstraint, FbxMaterial, FbxScene};
pub use gltf_import::{import_glb_scene, GlbAnimChannel, GlbAnimation, GlbImage, GlbMaterial, GlbScene, GlbSceneObject, GlbSkin};
pub use gltf_pbr::{export_scene_glb_pbr_anim, GlbPbrItem};
pub use gltf_skin::{export_morph_glb, export_skinned_glb, GlbSkinItem};
pub use gltf_tex::{encode_png_rgba8, export_textured_glb};
pub use image_codecs::{
    decode_bmp, decode_hdr, decode_png, decode_tga, encode_bmp, encode_hdr, encode_png,
    encode_tga_raw, encode_tga_rle, rgbe_decode_pixel, rgbe_encode_pixel, Image8, ImageF32,
};
pub use inflate::{inflate_raw, zlib_decompress};
pub use mdd::{read_mdd_bytes, write_mdd_bytes};
pub use openvdb::{parse_vdb_header, write_vdb_header_only, write_vdb_multi_leaf_float_grid, write_vdb_sparse_float_grid, VdbGridDescriptor, VdbHeader};
pub use pc2::{read_pc2_bytes, write_pc2_bytes};
pub use svg_freestyle::{export_svg_lines, extract_silhouette_and_crease_segments};
pub use usda::{export_scene_usda_string, export_scene_usda_with_materials, export_time_sampled_usda_string, export_usda_string, import_usda_string};
pub use usdc::{export_usdc_binary, export_usdc_binary_scene, import_usdc_binary, inspect_usdc_tables, parse_usdc_header, UsdcDecodedTable, UsdcHeader};
pub use usdc_ext::{import_usdc_shade_and_skel, UsdcMaterial, UsdcShadeSkel, UsdcSkeleton};

use aether_core::AetherError;
use aether_dna::BlendFile;
use aether_geometry::{Face, Mesh};
use aether_math::Transform;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub fn export_obj_string(mesh: &Mesh) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Exported by AETHER aether_io");
    let _ = writeln!(s, "o {}", mesh.name.replace(' ', "_"));
    for v in &mesh.vertices {
        let _ = writeln!(s, "v {} {} {}", v[0], v[1], v[2]);
    }
    for f in &mesh.faces {
        if f.vertices.len() < 3 {
            continue;
        }
        let _ = write!(s, "f");
        for &vi in &f.vertices {
            let _ = write!(s, " {}", vi + 1);
        }
        s.push('\n');
    }
    s
}

pub fn export_obj(mesh: &Mesh, path: &Path) -> Result<(), AetherError> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?;
    }
    fs::write(path, export_obj_string(mesh)).map_err(|e| AetherError::IoError(e.to_string()))
}

pub fn import_obj_string(text: &str, default_name: &str) -> Result<Mesh, AetherError> {
    let mut name = default_name.to_string();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        match parts.next() {
            Some("o") => {
                if let Some(n) = parts.next() {
                    name = n.to_string();
                }
            }
            Some("v") => {
                let coords: Vec<f64> = parts.take(3).filter_map(|p| p.parse::<f64>().ok()).collect();
                if coords.len() == 3 {
                    vertices.push([coords[0], coords[1], coords[2]]);
                }
            }
            Some("f") => {
                let mut fverts = Vec::new();
                for tok in parts {
                    let idx_s = tok.split('/').next().unwrap_or("");
                    if let Ok(raw_idx) = idx_s.parse::<i64>() {
                        let resolved = if raw_idx > 0 {
                            (raw_idx - 1) as usize
                        } else if raw_idx < 0 {
                            vertices.len().wrapping_add_signed(raw_idx as isize)
                        } else {
                            continue;
                        };
                        if resolved < vertices.len() {
                            fverts.push(resolved as u32);
                        }
                    }
                }
                if fverts.len() >= 3 {
                    faces.push(Face { vertices: fverts, material_index: 0, smooth: false });
                }
            }
            _ => {}
        }
    }
    if vertices.is_empty() {
        return Err(AetherError::ParseError("OBJ contains no vertices".into()));
    }
    Ok(Mesh::new(name, vertices, faces))
}

pub fn import_obj(path: &Path) -> Result<Mesh, AetherError> {
    let text = fs::read_to_string(path).map_err(|e| AetherError::IoError(e.to_string()))?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("ImportedOBJ");
    import_obj_string(&text, name)
}

pub fn export_stl_binary(mesh: &Mesh) -> Vec<u8> {
    let tri = mesh.triangulate();
    let mut out = Vec::with_capacity(84 + tri.triangles.len() * 50);
    let mut header = [0u8; 80];
    let label = b"AETHER Binary STL (Blender 5.2.2 LTS parity port)";
    let n_copy = label.len().min(80);
    header[..n_copy].copy_from_slice(&label[..n_copy]);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(tri.triangles.len() as u32).to_le_bytes());

    for &[i0, i1, i2] in &tri.triangles {
        let p = mesh.triangle_positions([i0, i1, i2]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        for c in [n.x, n.y, n.z] {
            out.extend_from_slice(&(c as f32).to_le_bytes());
        }
        for v in p {
            for c in [v.x, v.y, v.z] {
                out.extend_from_slice(&(c as f32).to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

pub fn export_stl_ascii(mesh: &Mesh) -> String {
    let tri = mesh.triangulate();
    let label: String = mesh.name.chars().map(|c| if c.is_ascii_whitespace() { '_' } else { c }).collect();
    let mut s = String::with_capacity(64 + tri.triangles.len() * 180);
    let _ = writeln!(s, "solid {label}");
    for &[i0, i1, i2] in &tri.triangles {
        let p = mesh.triangle_positions([i0, i1, i2]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize().unwrap_or(aether_math::Vec3::new(0.0, 0.0, 0.0));
        let _ = writeln!(s, "facet normal {} {} {}", n.x, n.y, n.z);
        let _ = writeln!(s, "  outer loop");
        for v in p {
            let _ = writeln!(s, "    vertex {} {} {}", v.x, v.y, v.z);
        }
        let _ = writeln!(s, "  endloop");
        let _ = writeln!(s, "endfacet");
    }
    let _ = writeln!(s, "endsolid {label}");
    s
}

pub fn import_stl_binary(bytes: &[u8], name: &str) -> Result<Mesh, AetherError> {
    if bytes.len() < 84 {
        return Err(AetherError::ParseError("Truncated binary STL header".into()));
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let expected = tri_count
        .checked_mul(50)
        .and_then(|c| c.checked_add(84))
        .ok_or_else(|| AetherError::ParseError("Binary STL triangle count overflow".into()))?;
    if bytes.len() < expected {
        return Err(AetherError::ParseError("Truncated binary STL body".into()));
    }
    let mut verts = Vec::with_capacity(tri_count.saturating_mul(3));
    let mut faces = Vec::with_capacity(tri_count);
    let mut off = 84usize;
    for _ in 0..tri_count {
        off += 12; // skip stored normal (recomputed)
        let base = verts.len() as u32;
        for _ in 0..3 {
            let x = f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
            let y = f32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
            let z = f32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err(AetherError::ParseError("Non-finite binary STL vertex".into()));
            }
            off += 12;
            verts.push([x as f64, y as f64, z as f64]);
        }
        off += 2; // attribute byte count
        faces.push(Face { vertices: vec![base, base + 1, base + 2], material_index: 0, smooth: false });
    }
    Ok(Mesh::new(name, verts, faces))
}

pub fn export_ply_ascii(mesh: &Mesh) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "ply");
    let _ = writeln!(s, "format ascii 1.0");
    let _ = writeln!(s, "comment Exported by AETHER aether_io");
    let _ = writeln!(s, "element vertex {}", mesh.vertices.len());
    let _ = writeln!(s, "property float x\nproperty float y\nproperty float z");
    let _ = writeln!(s, "element face {}", mesh.faces.len());
    let _ = writeln!(s, "property list uchar int vertex_indices");
    let _ = writeln!(s, "end_header");
    for v in &mesh.vertices {
        let _ = writeln!(s, "{} {} {}", v[0], v[1], v[2]);
    }
    for f in &mesh.faces {
        let _ = write!(s, "{}", f.vertices.len());
        for &vi in &f.vertices {
            let _ = write!(s, " {vi}");
        }
        s.push('\n');
    }
    s
}

/// Extract `(object_name, transform, mesh)` records directly from a `.blend` file using pure-Rust `aether_dna`.
pub fn load_blend_objects(path: &Path) -> Result<Vec<(String, Transform, Mesh)>, AetherError> {
    let bf = BlendFile::open(path)?;
    let meshes_by_ptr: BTreeMap<u64, Mesh> = bf
        .extract_meshes()
        .into_iter()
        .filter_map(|m| m.mesh.map(|gm| (m.old_ptr, gm)))
        .collect();
    let mut out = Vec::new();
    for obj in bf.extract_objects() {
        if let Some(m) = meshes_by_ptr.get(&obj.data_ptr) {
            out.push((obj.name, obj.transform, m.clone()));
        }
    }
    Ok(out)
}

/// Export a multi-object scene to binary glTF 2.0 (`.glb`) preserving every node, mesh, position, normal, and index buffer.
pub fn export_scene_glb_binary(meshes: &[(&str, &Mesh)]) -> Vec<u8> {
    if meshes.len() == 1 {
        return export_glb_binary(meshes[0].1);
    }
    let mut bin = Vec::<u8>::new();
    let mut bvs = Vec::<String>::new();
    let mut accs = Vec::<String>::new();
    let mut mesh_defs = Vec::<String>::new();
    let mut node_defs = Vec::<String>::new();
    let mut scene_nodes = Vec::<String>::new();

    for (idx, &(raw_name, mesh)) in meshes.iter().enumerate() {
        let name = raw_name.replace('"', "");
        let tri = mesh.triangulate();
        let pos_off = bin.len() as u32;
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for &v in &mesh.vertices {
            let fv = [v[0] as f32, v[1] as f32, v[2] as f32];
            for i in 0..3 {
                min_p[i] = min_p[i].min(fv[i]);
                max_p[i] = max_p[i].max(fv[i]);
                bin.extend_from_slice(&fv[i].to_le_bytes());
            }
        }
        let pos_len = bin.len() as u32 - pos_off;

        let norm_off = bin.len() as u32;
        for i in 0..mesh.vertices.len() {
            let n = mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            for c in n { bin.extend_from_slice(&(c as f32).to_le_bytes()); }
        }
        let norm_len = bin.len() as u32 - norm_off;

        let idx_off = bin.len() as u32;
        for &[a, b, c] in &tri.triangles {
            bin.extend_from_slice(&a.to_le_bytes());
            bin.extend_from_slice(&b.to_le_bytes());
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_len = bin.len() as u32 - idx_off;
        while bin.len() % 4 != 0 { bin.push(0); }

        let base_acc = idx * 3;
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{pos_off},"byteLength":{pos_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{norm_off},"byteLength":{norm_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{idx_off},"byteLength":{idx_len},"target":34963}}"#));

        let idx_cnt = tri.triangles.len() * 3;
        accs.push(format!(r#"{{"bufferView":{base_acc},"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#, mesh.vertices.len(), min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2]));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#, base_acc + 1, mesh.vertices.len()));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5125,"count":{idx_cnt},"type":"SCALAR"}}"#, base_acc + 2));

        mesh_defs.push(format!(r#"{{"name":"{name}","primitives":[{{"attributes":{{"POSITION":{base_acc},"NORMAL":{}}},"indices":{}}}]}}"#, base_acc + 1, base_acc + 2));
        node_defs.push(format!(r#"{{"mesh":{idx},"name":"{name}"}}"#));
        scene_nodes.push(idx.to_string());
    }

    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]}}"#,
        scene_nodes.join(","), node_defs.join(","), mesh_defs.join(","), bin.len(), bvs.join(","), accs.join(",")
    );
    let mut jbytes = json.into_bytes();
    while jbytes.len() % 4 != 0 { jbytes.push(b' '); }
    let total_len = 12 + 8 + jbytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&jbytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

/// Export mesh to binary glTF 2.0 (`.glb`) with exact positions, normals, and triangle indices.
pub fn export_glb_binary(mesh: &Mesh) -> Vec<u8> {
    let tri = mesh.triangulate();
    let mut bin = Vec::<u8>::new();
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for &v in &mesh.vertices {
        let fv = [v[0] as f32, v[1] as f32, v[2] as f32];
        for i in 0..3 {
            min_p[i] = min_p[i].min(fv[i]);
            max_p[i] = max_p[i].max(fv[i]);
            bin.extend_from_slice(&fv[i].to_le_bytes());
        }
    }
    let pos_bytes = (mesh.vertices.len() * 12) as u32;
    let norm_off = pos_bytes;
    for i in 0..mesh.vertices.len() {
        let n = mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        for c in n { bin.extend_from_slice(&(c as f32).to_le_bytes()); }
    }
    let norm_bytes = (mesh.vertices.len() * 12) as u32;
    let idx_off = pos_bytes + norm_bytes;
    for &[a, b, c] in &tri.triangles {
        bin.extend_from_slice(&a.to_le_bytes());
        bin.extend_from_slice(&b.to_le_bytes());
        bin.extend_from_slice(&c.to_le_bytes());
    }
    let idx_count = tri.triangles.len() * 3;
    let idx_bytes = (idx_count * 4) as u32;
    while bin.len() % 4 != 0 { bin.push(0); }

    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0,"name":"{}"}}],"meshes":[{{"name":"{}","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{},"target":34962}},{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}},{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34963}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":1,"componentType":5126,"count":{},"type":"VEC3"}},{{"bufferView":2,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
        mesh.name.replace('"', ""),
        mesh.name.replace('"', ""),
        bin.len(),
        pos_bytes,
        norm_off,
        norm_bytes,
        idx_off,
        idx_bytes,
        mesh.vertices.len(),
        min_p[0], min_p[1], min_p[2],
        max_p[0], max_p[1], max_p[2],
        mesh.vertices.len(),
        idx_count
    );
    let mut jbytes = json.into_bytes();
    while jbytes.len() % 4 != 0 { jbytes.push(b' '); }

    let total_len = 12 + 8 + jbytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&jbytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

/// Pure-Rust binary glTF 2.0 (`.glb`) importer (reads JSON + BIN chunks, POSITION `f32x3`,
/// optional NORMAL `f32x3`, and `u16`/`u32` SCALAR indices).
pub fn import_glb_binary(bytes: &[u8]) -> Result<Mesh, AetherError> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(AetherError::ParseError("Invalid glTF GLB magic".into()));
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(AetherError::ParseError(format!("Unsupported GLB version {version}")));
    }
    let j_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let j_end = 20 + j_len;
    if j_end + 8 > bytes.len() || &bytes[16..20] != b"JSON" {
        return Err(AetherError::ParseError("Missing or truncated GLB JSON chunk".into()));
    }
    let json_val: serde_json::Value = serde_json::from_slice(&bytes[20..j_end])
        .map_err(|e| AetherError::ParseError(format!("Invalid GLB JSON: {e}")))?;
    let b_len = u32::from_le_bytes(bytes[j_end..j_end + 4].try_into().unwrap()) as usize;
    let b_start = j_end + 8;
    let b_end = (b_start + b_len).min(bytes.len());
    let bin = &bytes[b_start..b_end];

    let mesh_obj = json_val["meshes"].get(0).ok_or_else(|| AetherError::ParseError("GLB has no meshes".into()))?;
    let name = mesh_obj["name"].as_str().unwrap_or("ImportedGLB");
    let prim = mesh_obj["primitives"].get(0).ok_or_else(|| AetherError::ParseError("GLB mesh has no primitives".into()))?;
    let accs = json_val["accessors"].as_array().ok_or_else(|| AetherError::ParseError("Missing accessors".into()))?;
    let bvs = json_val["bufferViews"].as_array().ok_or_else(|| AetherError::ParseError("Missing bufferViews".into()))?;

    let pos_acc_idx = prim["attributes"]["POSITION"].as_u64().ok_or_else(|| AetherError::ParseError("Missing POSITION accessor".into()))? as usize;
    let pos_acc = &accs[pos_acc_idx];
    let pos_bv = &bvs[pos_acc["bufferView"].as_u64().unwrap_or(0) as usize];
    let pos_off = pos_bv["byteOffset"].as_u64().unwrap_or(0) as usize + pos_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let pos_cnt = pos_acc["count"].as_u64().unwrap_or(0) as usize;
    let mut vertices = Vec::with_capacity(pos_cnt);
    for i in 0..pos_cnt {
        let o = pos_off + i * 12;
        if o + 12 > bin.len() { break; }
        let x = f32::from_le_bytes(bin[o..o + 4].try_into().unwrap()) as f64;
        let y = f32::from_le_bytes(bin[o + 4..o + 8].try_into().unwrap()) as f64;
        let z = f32::from_le_bytes(bin[o + 8..o + 12].try_into().unwrap()) as f64;
        vertices.push([x, y, z]);
    }

    let mut faces = Vec::new();
    if let Some(idx_acc_i) = prim["indices"].as_u64() {
        let idx_acc = &accs[idx_acc_i as usize];
        let idx_bv = &bvs[idx_acc["bufferView"].as_u64().unwrap_or(0) as usize];
        let off0 = idx_bv["byteOffset"].as_u64().unwrap_or(0) as usize + idx_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let cnt = idx_acc["count"].as_u64().unwrap_or(0) as usize;
        let ctype = idx_acc["componentType"].as_u64().unwrap_or(5125);
        let mut indices = Vec::with_capacity(cnt);
        match ctype {
            5123 => {
                for i in 0..cnt {
                    let o = off0 + i * 2;
                    if o + 2 <= bin.len() { indices.push(u16::from_le_bytes(bin[o..o + 2].try_into().unwrap()) as u32); }
                }
            }
            _ => {
                for i in 0..cnt {
                    let o = off0 + i * 4;
                    if o + 4 <= bin.len() { indices.push(u32::from_le_bytes(bin[o..o + 4].try_into().unwrap())); }
                }
            }
        }
        for tri in indices.chunks_exact(3) {
            faces.push(Face { vertices: vec![tri[0], tri[1], tri[2]], material_index: 0, smooth: false });
        }
    }
    Ok(Mesh::new(name, vertices, faces))
}

/// Export mesh to binary little-endian `.ply` matching Blender `ply_export_header.cc`.
pub fn export_ply_binary_le(mesh: &Mesh) -> Vec<u8> {
    let mut hdr = String::new();
    let _ = writeln!(hdr, "ply");
    let _ = writeln!(hdr, "format binary_little_endian 1.0");
    let _ = writeln!(hdr, "comment Exported by AETHER aether_io");
    let _ = writeln!(hdr, "element vertex {}", mesh.vertices.len());
    let _ = writeln!(hdr, "property float x\nproperty float y\nproperty float z");
    let _ = writeln!(hdr, "element face {}", mesh.faces.len());
    let _ = writeln!(hdr, "property list uchar uint vertex_indices");
    let _ = writeln!(hdr, "end_header");
    let mut out = hdr.into_bytes();
    out.reserve(mesh.vertices.len() * 12 + mesh.faces.len() * 17);
    for v in &mesh.vertices {
        out.extend_from_slice(&(v[0] as f32).to_le_bytes());
        out.extend_from_slice(&(v[1] as f32).to_le_bytes());
        out.extend_from_slice(&(v[2] as f32).to_le_bytes());
    }
    for f in &mesh.faces {
        let cnt = f.vertices.len().min(u8::MAX as usize);
        out.push(cnt as u8);
        for &vi in f.vertices.iter().take(cnt) {
            out.extend_from_slice(&vi.to_le_bytes());
        }
    }
    out
}

#[derive(Clone, Copy)]
enum PlyScalar { I8, U8, I16, U16, I32, U32, F32, F64 }

impl PlyScalar {
    fn parse(tok: &str) -> Option<Self> {
        Some(match tok {
            "char" | "int8" => Self::I8,
            "uchar" | "uint8" => Self::U8,
            "short" | "int16" => Self::I16,
            "ushort" | "uint16" => Self::U16,
            "int" | "int32" => Self::I32,
            "uint" | "uint32" => Self::U32,
            "float" | "float32" => Self::F32,
            "double" | "float64" => Self::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self { Self::I8 | Self::U8 => 1, Self::I16 | Self::U16 => 2, Self::I32 | Self::U32 | Self::F32 => 4, Self::F64 => 8 }
    }
    fn read_f64(self, bytes: &[u8], off: &mut usize, le: bool) -> Result<f64, AetherError> {
        let n = self.size();
        let sl = bytes.get(*off..off.checked_add(n).ok_or_else(|| AetherError::ParseError("PLY offset overflow".into()))?)
            .ok_or_else(|| AetherError::ParseError("Truncated PLY binary payload".into()))?;
        *off += n;
        let v = match self {
            Self::I8 => sl[0] as i8 as f64,
            Self::U8 => sl[0] as f64,
            Self::I16 => (if le { i16::from_le_bytes(sl.try_into().unwrap()) } else { i16::from_be_bytes(sl.try_into().unwrap()) }) as f64,
            Self::U16 => (if le { u16::from_le_bytes(sl.try_into().unwrap()) } else { u16::from_be_bytes(sl.try_into().unwrap()) }) as f64,
            Self::I32 => (if le { i32::from_le_bytes(sl.try_into().unwrap()) } else { i32::from_be_bytes(sl.try_into().unwrap()) }) as f64,
            Self::U32 => (if le { u32::from_le_bytes(sl.try_into().unwrap()) } else { u32::from_be_bytes(sl.try_into().unwrap()) }) as f64,
            Self::F32 => (if le { f32::from_le_bytes(sl.try_into().unwrap()) } else { f32::from_be_bytes(sl.try_into().unwrap()) }) as f64,
            Self::F64 => if le { f64::from_le_bytes(sl.try_into().unwrap()) } else { f64::from_be_bytes(sl.try_into().unwrap()) },
        };
        Ok(v)
    }
    fn read_usize(self, bytes: &[u8], off: &mut usize, le: bool) -> Result<usize, AetherError> {
        let v = self.read_f64(bytes, off, le)?;
        if !v.is_finite() || v < 0.0 || v.fract() != 0.0 || v > u32::MAX as f64 {
            return Err(AetherError::ParseError("Invalid PLY binary integer index".into()));
        }
        Ok(v as usize)
    }
}

enum PlyProp { Scalar(PlyScalar, String), List(PlyScalar, PlyScalar, String) }
struct PlyElem { name: String, count: usize, props: Vec<PlyProp> }

fn parse_ply_header_lines(lines: &[&str]) -> Result<(&'static str, Vec<PlyElem>), AetherError> {
    if lines.first().map(|s| s.trim()) != Some("ply") {
        return Err(AetherError::ParseError("Invalid PLY magic".into()));
    }
    let mut format: Option<&'static str> = None;
    let mut elems: Vec<PlyElem> = Vec::new();
    for &raw in &lines[1..] {
        let t = raw.trim();
        if t.is_empty() || t.starts_with("comment ") || t == "comment" || t.starts_with("obj_info ") {
            continue;
        }
        let toks: Vec<&str> = t.split_whitespace().collect();
        match toks.first().copied() {
            Some("format") if toks.len() == 3 && toks[2] == "1.0" => {
                format = Some(match toks[1] {
                    "ascii" => "ascii",
                    "binary_little_endian" => "binary_little_endian",
                    "binary_big_endian" => "binary_big_endian",
                    other => return Err(AetherError::ParseError(format!("Unsupported PLY format '{other}'"))),
                });
            }
            Some("element") if toks.len() == 3 => {
                let count = toks[2].parse::<usize>().map_err(|_| AetherError::ParseError("Bad PLY element count".into()))?;
                elems.push(PlyElem { name: toks[1].into(), count, props: Vec::new() });
            }
            Some("property") if !elems.is_empty() => {
                let cur = elems.last_mut().unwrap();
                if toks.len() == 5 && toks[1] == "list" {
                    let ct = PlyScalar::parse(toks[2]).ok_or_else(|| AetherError::ParseError("Bad PLY list count type".into()))?;
                    let it = PlyScalar::parse(toks[3]).ok_or_else(|| AetherError::ParseError("Bad PLY list item type".into()))?;
                    cur.props.push(PlyProp::List(ct, it, toks[4].into()));
                } else if toks.len() == 3 {
                    let st = PlyScalar::parse(toks[1]).ok_or_else(|| AetherError::ParseError("Bad PLY scalar type".into()))?;
                    cur.props.push(PlyProp::Scalar(st, toks[2].into()));
                } else {
                    return Err(AetherError::ParseError("Malformed PLY property line".into()));
                }
            }
            Some("end_header") => break,
            _ => return Err(AetherError::ParseError(format!("Invalid PLY header line '{t}'"))),
        }
    }
    let fmt = format.ok_or_else(|| AetherError::ParseError("Missing PLY format header".into()))?;
    Ok((fmt, elems))
}

fn ply_xyz_indices(el: &PlyElem) -> Result<[usize; 3], AetherError> {
    let find = |k: &str| el.props.iter().position(|p| matches!(p, PlyProp::Scalar(_, n) if n == k));
    match (find("x"), find("y"), find("z")) {
        (Some(ix), Some(iy), Some(iz)) => Ok([ix, iy, iz]),
        _ => Err(AetherError::ParseError("PLY vertex element missing x/y/z".into())),
    }
}

/// Binary `.ply` importer supporting `binary_little_endian 1.0` and `binary_big_endian 1.0`,
/// arbitrary extra vertex properties (normals/UVs/colors), and strict bounds/truncation checks.
pub fn import_ply_binary(bytes: &[u8], default_name: &str) -> Result<Mesh, AetherError> {
    let marker = b"end_header";
    let mut header_end = None;
    let mut body_off = 0usize;
    let scan_lim = bytes.len().min(65_536);
    let mut pos = 0usize;
    while pos < scan_lim {
        let nl = bytes[pos..scan_lim].iter().position(|&b| b == b'\n').ok_or_else(|| AetherError::ParseError("Unterminated PLY header".into()))?;
        let line_end = pos + nl;
        let line = &bytes[pos..line_end];
        let trimmed = line.strip_suffix(b"\r").unwrap_or(line);
        if trimmed == marker {
            header_end = Some(line_end);
            body_off = line_end + 1;
            break;
        }
        pos = line_end + 1;
    }
    let h_end = header_end.ok_or_else(|| AetherError::ParseError("Missing PLY end_header".into()))?;
    let h_str = std::str::from_utf8(&bytes[..h_end]).map_err(|_| AetherError::ParseError("Invalid UTF-8 PLY header".into()))?;
    let lines: Vec<&str> = h_str.lines().collect();
    let (fmt, elems) = parse_ply_header_lines(&lines)?;
    if fmt == "ascii" {
        let body = std::str::from_utf8(bytes).map_err(|_| AetherError::ParseError("Invalid UTF-8 ASCII PLY".into()))?;
        return import_ply_ascii(body, default_name);
    }
    let le = fmt == "binary_little_endian";
    let mut off = body_off;
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for el in &elems {
        if el.name == "vertex" {
            let [ix, iy, iz] = ply_xyz_indices(el)?;
            if el.count > 16_000_000 {
                return Err(AetherError::ParseError("PLY vertex count exceeds limit".into()));
            }
            verts.reserve(el.count);
            for _ in 0..el.count {
                let mut xyz = [0.0f64; 3];
                for (pi, prop) in el.props.iter().enumerate() {
                    match prop {
                        PlyProp::Scalar(st, _) => {
                            let val = st.read_f64(bytes, &mut off, le)?;
                            if pi == ix { xyz[0] = val; } else if pi == iy { xyz[1] = val; } else if pi == iz { xyz[2] = val; }
                        }
                        PlyProp::List(ct, it, _) => {
                            let n = ct.read_usize(bytes, &mut off, le)?;
                            let skip = n.checked_mul(it.size()).ok_or_else(|| AetherError::ParseError("PLY list overflow".into()))?;
                            off = off.checked_add(skip).ok_or_else(|| AetherError::ParseError("PLY offset overflow".into()))?;
                            if off > bytes.len() { return Err(AetherError::ParseError("Truncated PLY binary payload".into())); }
                        }
                    }
                }
                if xyz.iter().any(|v| !v.is_finite()) {
                    return Err(AetherError::ParseError("Non-finite PLY vertex".into()));
                }
                verts.push(xyz);
            }
        } else if el.name == "face" {
            if el.count > 16_000_000 {
                return Err(AetherError::ParseError("PLY face count exceeds limit".into()));
            }
            let list_idx = el.props.iter().position(|p| matches!(p, PlyProp::List(_, _, n) if n == "vertex_indices" || n == "vertex_index"))
                .ok_or_else(|| AetherError::ParseError("PLY face element missing vertex_indices list".into()))?;
            faces.reserve(el.count);
            for _ in 0..el.count {
                for (pi, prop) in el.props.iter().enumerate() {
                    match prop {
                        PlyProp::Scalar(st, _) => { let _ = st.read_f64(bytes, &mut off, le)?; }
                        PlyProp::List(ct, it, _) => {
                            let cnt = ct.read_usize(bytes, &mut off, le)?;
                            if pi == list_idx {
                                if cnt < 3 || cnt > verts.len().max(3) {
                                    return Err(AetherError::ParseError("Invalid PLY face vertex count".into()));
                                }
                                let mut fverts = Vec::with_capacity(cnt);
                                for _ in 0..cnt {
                                    let idx = it.read_usize(bytes, &mut off, le)?;
                                    if idx >= verts.len() {
                                        return Err(AetherError::ParseError("PLY index out of bounds".into()));
                                    }
                                    fverts.push(idx as u32);
                                }
                                faces.push(Face { vertices: fverts, material_index: 0, smooth: false });
                            } else {
                                let skip = cnt.checked_mul(it.size()).ok_or_else(|| AetherError::ParseError("PLY list overflow".into()))?;
                                off = off.checked_add(skip).ok_or_else(|| AetherError::ParseError("PLY offset overflow".into()))?;
                                if off > bytes.len() { return Err(AetherError::ParseError("Truncated PLY binary payload".into())); }
                            }
                        }
                    }
                }
            }
        } else {
            for _ in 0..el.count {
                for prop in &el.props {
                    match prop {
                        PlyProp::Scalar(st, _) => { let _ = st.read_f64(bytes, &mut off, le)?; }
                        PlyProp::List(ct, it, _) => {
                            let cnt = ct.read_usize(bytes, &mut off, le)?;
                            let skip = cnt.checked_mul(it.size()).ok_or_else(|| AetherError::ParseError("PLY list overflow".into()))?;
                            off = off.checked_add(skip).ok_or_else(|| AetherError::ParseError("PLY offset overflow".into()))?;
                            if off > bytes.len() { return Err(AetherError::ParseError("Truncated PLY binary payload".into())); }
                        }
                    }
                }
            }
        }
    }
    if verts.is_empty() {
        return Err(AetherError::ParseError("PLY contains no vertices".into()));
    }
    Ok(Mesh::new(default_name, verts, faces))
}

/// ASCII `.ply` importer (vertices + polygon faces, arbitrary vertex property ordering, strict validation).
pub fn import_ply_ascii(text: &str, default_name: &str) -> Result<Mesh, AetherError> {
    let all_lines: Vec<&str> = text.lines().collect();
    let end_pos = all_lines.iter().position(|l| l.trim() == "end_header")
        .ok_or_else(|| AetherError::ParseError("Missing PLY end_header".into()))?;
    let (fmt, elems) = parse_ply_header_lines(&all_lines[..=end_pos])?;
    if fmt != "ascii" {
        return Err(AetherError::ParseError(format!("Expected ASCII PLY, got '{fmt}'")));
    }
    let mut rows = all_lines[end_pos + 1..].iter().map(|s| s.trim()).filter(|s| !s.is_empty());
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for el in &elems {
        if el.name == "vertex" {
            let [ix, iy, iz] = ply_xyz_indices(el)?;
            let need = ix.max(iy).max(iz) + 1;
            verts.reserve(el.count);
            for _ in 0..el.count {
                let line = rows.next().ok_or_else(|| AetherError::ParseError("Truncated PLY vertex section".into()))?;
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < need {
                    return Err(AetherError::ParseError("Truncated PLY vertex row".into()));
                }
                let x: f64 = parts[ix].parse().map_err(|_| AetherError::ParseError("Bad PLY x coord".into()))?;
                let y: f64 = parts[iy].parse().map_err(|_| AetherError::ParseError("Bad PLY y coord".into()))?;
                let z: f64 = parts[iz].parse().map_err(|_| AetherError::ParseError("Bad PLY z coord".into()))?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err(AetherError::ParseError("Non-finite PLY vertex".into()));
                }
                verts.push([x, y, z]);
            }
        } else if el.name == "face" {
            faces.reserve(el.count);
            for _ in 0..el.count {
                let line = rows.next().ok_or_else(|| AetherError::ParseError("Truncated PLY face section".into()))?;
                let parts: Vec<&str> = line.split_whitespace().collect();
                let cnt: usize = parts.first().ok_or_else(|| AetherError::ParseError("Empty PLY face row".into()))?
                    .parse().map_err(|_| AetherError::ParseError("Bad PLY face count".into()))?;
                if cnt < 3 || parts.len() < 1 + cnt {
                    return Err(AetherError::ParseError("Invalid or truncated PLY face row".into()));
                }
                let mut fverts = Vec::with_capacity(cnt);
                for s in &parts[1..1 + cnt] {
                    let idx: usize = s.parse().map_err(|_| AetherError::ParseError("Bad PLY face index".into()))?;
                    if idx >= verts.len() {
                        return Err(AetherError::ParseError("PLY index out of bounds".into()));
                    }
                    fverts.push(idx as u32);
                }
                faces.push(Face { vertices: fverts, material_index: 0, smooth: false });
            }
        } else {
            for _ in 0..el.count {
                let _ = rows.next();
            }
        }
    }
    if verts.is_empty() {
        return Err(AetherError::ParseError("PLY contains no vertices".into()));
    }
    Ok(Mesh::new(default_name, verts, faces))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_stl_ply_glb_round_trips_preserve_geometry() {
        let cube = Mesh::create_box("TestCube", [2.0, 2.0, 2.0]);
        let glb = export_glb_binary(&cube);
        assert!(glb.starts_with(b"glTF"));
        let declared_len = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        assert_eq!(declared_len, glb.len());
        let glb_back = import_glb_binary(&glb).unwrap();
        assert_eq!(glb_back.vertices.len(), 8);
        assert_eq!(glb_back.faces.len(), 12);
        assert!((glb_back.signed_volume() - 8.0).abs() < 1e-6);

        let ply_txt = export_ply_ascii(&cube);
        let ply_back = import_ply_ascii(&ply_txt, "PlyCube").unwrap();
        assert_eq!(ply_back.vertices.len(), 8);
        assert_eq!(ply_back.faces.len(), 6);
        let obj = export_obj_string(&cube);
        let obj_back = import_obj_string(&obj, "fallback").unwrap();
        assert_eq!(obj_back.vertices.len(), 8);
        assert_eq!(obj_back.faces.len(), 6);
        assert!((obj_back.signed_volume() - 8.0).abs() < 1e-12);

        let stl = export_stl_binary(&cube);
        let stl_back = import_stl_binary(&stl, "StlCube").unwrap();
        assert_eq!(stl_back.faces.len(), 12);
        assert!((stl_back.signed_volume() - 8.0).abs() < 1e-6);

        let ply = export_ply_ascii(&cube);
        assert!(ply.contains("element vertex 8"));
        assert!(ply.contains("element face 6"));

        let usda = export_usda_string(&cube);
        assert!(usda.starts_with("#usda 1.0"));
        let usda_back = import_usda_string(&usda, "Fallback").unwrap();
        assert_eq!(usda_back.vertices.len(), 8);
        assert_eq!(usda_back.faces.len(), 6);
        assert!((usda_back.signed_volume() - 8.0).abs() < 1e-5);

        let pixels = vec![[1.5_f32, 0.25, 0.75], [0.0, 2.0, 0.5], [0.1, 0.2, 0.3], [4.0, 1.0, 0.0]];
        let exr = export_exr_rgb_f32(2, 2, &pixels).unwrap();
        let (ew, eh, epx) = import_exr_rgb_f32(&exr).unwrap();
        assert_eq!((ew, eh), (2, 2));
        assert_eq!(epx[0], [1.5, 0.25, 0.75]);
        assert_eq!(epx[3], [4.0, 1.0, 0.0]);

        let rgba = vec![[1.0_f32, 0.5, 0.0, 1.0], [0.0, 0.0, 0.0, 0.0]];
        let exr16 = export_exr_rgba_f16(2, 1, &rgba).unwrap();
        assert!(exr16.starts_with(&[0x76, 0x2F, 0x31, 0x01]));
        let sc_usda = export_scene_usda_string(&[("A", &cube), ("B", &cube)]);
        assert!(sc_usda.contains("def Mesh \"A\"") && sc_usda.contains("def Mesh \"B\""));
        let sc_glb = export_scene_glb_binary(&[("A", &cube), ("B", &cube)]);
        assert!(sc_glb.starts_with(b"glTF"));
        let fbx = export_fbx_ascii_string(&[("CubeA", &cube)]);
        assert!(fbx.contains("FBXVersion: 7400") && fbx.contains("PolygonVertexIndex:"));
        let fbx_bin = export_fbx_binary(&[("CubeBin", &cube)]);
        let fbx_back = import_fbx_binary(&fbx_bin).unwrap();
        assert_eq!(fbx_back.len(), 1);
        assert_eq!(fbx_back[0].vertices.len(), 8);
        assert_eq!(fbx_back[0].faces.len(), 6);
        assert!((fbx_back[0].signed_volume() - 8.0).abs() < 1e-12);
    }

    #[test]
    fn load_blend_objects_reads_real_blender_5_2_2_cube() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("ref_cube_522.blend");
        let objs = load_blend_objects(&p).unwrap();
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0].0, "Cube");
        assert!((objs[0].2.signed_volume() - 8.0).abs() < 1e-6);
    }

    #[test]
    fn svg_freestyle_exports_valid_line_segments() {
        let svg = export_svg_lines(640, 480, &[([10.0, 20.0], [100.5, 240.25]), ([0.0, 0.0], [640.0, 480.0])], "#ff0000", 1.5);
        assert!(svg.starts_with(r#"<?xml version="1.0""#));
        assert!(svg.contains(r#"width="640" height="480""#));
        assert!(svg.contains(r#"<line x1="10.00" y1="20.00" x2="100.50" y2="240.25"/>"#));
        assert!(svg.ends_with("</svg>\n"));
    }

    #[test]
    fn gltf_pbr_anim_and_usda_materials_serialize_cleanly() {
        let cube = Mesh::create_box("PbrBox", [1.0, 1.0, 1.0]);
        let keys = [(0.0_f32, [0.0, 0.0, 0.0]), (1.0, [2.0, 1.0, 0.0])];
        let glb = export_scene_glb_pbr_anim(&[GlbPbrItem {
            name: "HeroPbr",
            mesh: &cube,
            base_color: [0.9, 0.2, 0.1, 1.0],
            metallic: 0.8,
            roughness: 0.25,
            translation_keys: &keys,
        }]);
        assert!(glb.starts_with(b"glTF"));
        let j_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let j_str = std::str::from_utf8(&glb[20..20 + j_len]).unwrap();
        assert!(j_str.contains("pbrMetallicRoughness") && j_str.contains("AetherAnim"));
        let usda = export_scene_usda_with_materials(&[("HeroUsd", &cube, [0.2, 0.6, 0.9], 0.7, 0.3)]);
        assert!(usda.contains("UsdPreviewSurface") && usda.contains("material:binding"));
    }
}

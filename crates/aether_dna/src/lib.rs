#![forbid(unsafe_code)]
//! Pure-Rust native `.blend` binary reader modeled directly on Blender 5.2.2 LTS:
//! - `source/blender/blenloader_core/BLO_core_blend_header.hh` (`BLENDER17-01vXXXX` + legacy 12-byte)
//! - `source/blender/blenloader_core/BLO_core_bhead.hh` (`BHead4`, `SmallBHead8`, `LargeBHead8`)
//! - `source/blender/makesdna/intern/dna_genfile.cc` (`DNA1` SDNA: `NAME`, `TYPE`, `TLEN`, `STRC`)
//! - Blender 5.x `AttributeStorage` (`dna_attributes` -> `Attribute` -> `AttributeArray`) + legacy
//!   `CustomData` fallback (`position`, `.edge_verts`, `.corner_vert`, `poly_offset_indices`)
//! - Pure-Rust Zstandard decompression (`ruzstd`) for Blender 5.x default compressed `.blend` files.
//!
//! Zero Blender subprocess needed! Zero `unsafe`!

pub mod blend_thumb;
pub mod override_lib;
pub mod sdna_compat;
mod codex_w2_legacy;
pub mod thumb;
mod codex_deform;
pub mod writer;
pub mod writer_anim;
pub mod writer_combined;
pub mod writer_rig;
pub use thumb::{extract_blend_thumbnail, BlendThumbnail};
pub use writer::{
    export_blend_scene, export_full_blend_scene, wrap_zstd_raw_frame, write_mesh_blend_v5,
    write_mesh_with_modifiers_blend_v5, write_multi_mesh_blend_v5, write_scene_blend_v5,
    write_scene_blend_zstd_v5, BlendActionSpec, BlendArmatureSpec, BlendCameraSpec,
    BlendDriverSpec, BlendFCurveSpec, BlendFullScene, BlendGeoNodeTreeSpec, BlendGreasePencilSpec,
    BlendLightKind, BlendLightSpec, BlendLimitLocSpec, BlendMaterialSpec, BlendMeshItem, BlendMeshSpec,
    BlendModItem, BlendNlaStripSpec, BlendPoseChannelSpec, BlendScenePatch,
};
pub use writer_anim::{write_action_fcurve_blend_v5, write_action_multi_fcurve_blend_v5, BlendKeyframeItem};
pub use writer_combined::{write_combined_scene_blend_v5, BlendCombinedSpec};
pub use writer_rig::{write_armature_action_blend_v5, BlendBoneItem};

use aether_core::AetherError;
use aether_geometry::{Face, Mesh};
use aether_math::Transform;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BHeadFormat {
    BHead4,
    SmallBHead8,
    LargeBHead8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlendHeader {
    pub file_format_version: u8,
    pub pointer_size: u8,
    pub little_endian: bool,
    pub file_version: u32,
    pub bhead_format: BHeadFormat,
    pub compressed: String,
    pub header_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BHead {
    pub code: String,
    pub sdna_nr: i32,
    pub old_ptr: u64,
    pub len: usize,
    pub nr: i64,
    pub data_offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdnaField {
    pub type_name: String,
    pub raw_name: String,
    pub field_name: String,
    pub offset: usize,
    pub size: usize,
    pub is_pointer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdnaStruct {
    pub name: String,
    pub size: usize,
    pub fields: Vec<SdnaField>,
}

impl SdnaStruct {
    pub fn field(&self, name: &str) -> Option<&SdnaField> {
        self.fields.iter().find(|f| f.field_name == name)
    }

    pub fn field_offset(&self, name: &str) -> Option<usize> {
        self.field(name).map(|f| f.offset)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdnaSchema {
    pub names: Vec<String>,
    pub types: Vec<String>,
    pub type_lens: Vec<u16>,
    pub structs: Vec<SdnaStruct>,
    pub struct_by_name: BTreeMap<String, usize>,
}

impl SdnaSchema {
    pub fn get_struct(&self, name: &str) -> Option<&SdnaStruct> {
        self.struct_by_name.get(name).map(|&i| &self.structs[i])
    }

    pub fn field_path_offset(&self, struct_name: &str, path: &str) -> Option<usize> {
        let mut cur_struct = self.get_struct(struct_name)?;
        let mut total = 0usize;
        let parts: Vec<&str> = path.split('.').collect();
        for (i, part) in parts.iter().enumerate() {
            let f = cur_struct.field(part)?;
            total += f.offset;
            if i + 1 < parts.len() {
                cur_struct = self.get_struct(&f.type_name)?;
            }
        }
        Some(total)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendCameraRecord {
    pub name: String,
    pub lens_mm: f32,
    pub sensor_x_mm: f32,
    pub clip_start: f32,
    pub clip_end: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendLightRecord {
    pub name: String,
    pub light_type: i16,
    pub energy: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendMaterialRecord {
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSceneRecord {
    pub name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub frame_current: i32,
    pub fps: i16,
    pub res_x: i32,
    pub res_y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendObjectRecord {
    pub name: String,
    pub object_type: i16,
    pub old_ptr: u64,
    pub data_ptr: u64,
    pub transform: Transform,
    pub modifiers: Vec<(String, i32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendMeshRecord {
    pub name: String,
    pub old_ptr: u64,
    pub totvert: i32,
    pub totedge: i32,
    pub totpoly: i32,
    pub totloop: i32,
    pub storage_source: String,
    pub mesh: Option<Mesh>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendNamedBlock {
    pub code: String,
    pub name: String,
    pub old_ptr: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendFileSummary {
    pub header: BlendHeader,
    pub block_count: usize,
    pub block_code_counts: BTreeMap<String, usize>,
    pub sdna_name_count: usize,
    pub sdna_type_count: usize,
    pub sdna_struct_count: usize,
    pub objects: Vec<BlendObjectRecord>,
    pub meshes: Vec<BlendMeshRecord>,
    pub cameras: Vec<BlendNamedBlock>,
    pub camera_details: Vec<BlendCameraRecord>,
    pub lights: Vec<BlendNamedBlock>,
    pub light_details: Vec<BlendLightRecord>,
    pub materials: Vec<BlendNamedBlock>,
    pub material_details: Vec<BlendMaterialRecord>,
    pub armatures: Vec<BlendNamedBlock>,
    pub actions: Vec<BlendNamedBlock>,
    pub node_trees: Vec<BlendNamedBlock>,
    pub scenes: Vec<BlendNamedBlock>,
    pub scene_details: Vec<BlendSceneRecord>,
}

pub struct BlendFile {
    pub header: BlendHeader,
    pub raw: Vec<u8>,
    pub blocks: Vec<BHead>,
    pub block_by_old_ptr: BTreeMap<u64, usize>,
    pub sdna: SdnaSchema,
}

impl BlendFile {
    pub fn open(path: &Path) -> Result<Self, AetherError> {
        let bytes = fs::read(path).map_err(|e| AetherError::IoError(e.to_string()))?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, AetherError> {
        let (raw, compressed) = decompress_if_needed(bytes)?;
        let header = parse_header(&raw, compressed)?;
        let (blocks, block_by_old_ptr) = parse_bheads(&raw, &header)?;

        let dna_block = blocks
            .iter()
            .find(|b| b.code == "DNA1")
            .ok_or_else(|| AetherError::ParseError("Missing DNA1 block in .blend file".into()))?;
        let dna_end = dna_block
            .data_offset
            .checked_add(dna_block.len)
            .ok_or_else(|| AetherError::ParseError("DNA1 block offset overflow".into()))?;
        let dna_slice = raw
            .get(dna_block.data_offset..dna_end)
            .ok_or_else(|| AetherError::ParseError("Truncated DNA1 block".into()))?;
        let sdna = parse_sdna(dna_slice, header.pointer_size as usize, header.little_endian)?;

        Ok(Self {
            header,
            raw,
            blocks,
            block_by_old_ptr,
            sdna,
        })
    }

    fn block_slice(&self, b: &BHead) -> Option<&[u8]> {
        self.raw.get(b.data_offset..b.data_offset.checked_add(b.len)?)
    }

    fn block_by_ptr(&self, ptr: u64) -> Option<&BHead> {
        if ptr == 0 {
            return None;
        }
        self.block_by_old_ptr.get(&ptr).map(|&i| &self.blocks[i])
    }

    fn read_cstr_at(&self, data: &[u8], off: usize, max_len: usize) -> String {
        let Some(slice) = data.get(off..data.len().min(off + max_len)) else {
            return String::new();
        };
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).into_owned()
    }

    fn read_id_name(&self, data: &[u8]) -> String {
        let id_name = self.sdna.get_struct("ID").and_then(|s| s.field("name"));
        let off = id_name.map(|f| f.offset).unwrap_or(0);
        // Blender <5.0 uses char name[66]; Blender 5.x expanded MAX_ID_NAME to 258.
        let max_len = id_name.map(|f| f.size).filter(|&sz| sz > 0).unwrap_or(66);
        // Blender ID names are 2-char type prefix (e.g. "OBCube", "MECube")
        let s = self.read_cstr_at(data, off, max_len);
        if s.len() > 2 {
            s[2..].to_string()
        } else {
            s
        }
    }

    fn read_ptr(&self, data: &[u8], off: usize) -> u64 {
        let le = self.header.little_endian;
        if self.header.pointer_size == 8 {
            read_u64(data, off, le).unwrap_or(0)
        } else {
            read_u32(data, off, le).unwrap_or(0) as u64
        }
    }

    pub fn extract_objects(&self) -> Vec<BlendObjectRecord> {
        let Some(ob_s) = self.sdna.get_struct("Object") else {
            return Vec::new();
        };
        let le = self.header.little_endian;
        let off_type = ob_s.field_offset("type");
        let off_data = ob_s.field_offset("data");
        let off_loc = ob_s.field_offset("loc");
        let off_rot = ob_s.field_offset("rot");
        let off_scale = ob_s.field_offset("scale").or_else(|| ob_s.field_offset("size"));

        let mut out = Vec::new();
        for b in &self.blocks {
            if b.code != "OB" {
                continue;
            }
            let Some(d) = self.block_slice(b) else { continue };
            let name = self.read_id_name(d);
            let object_type = off_type.and_then(|o| read_i16(d, o, le)).unwrap_or(0);
            let data_ptr = off_data.map(|o| self.read_ptr(d, o)).unwrap_or(0);
            let loc = off_loc
                .and_then(|o| read_f32x3(d, o, le))
                .unwrap_or([0.0, 0.0, 0.0]);
            let rot = off_rot
                .and_then(|o| read_f32x3(d, o, le))
                .unwrap_or([0.0, 0.0, 0.0]);
            let scale = off_scale
                .and_then(|o| read_f32x3(d, o, le))
                .unwrap_or([1.0, 1.0, 1.0]);
            let modifiers = self.extract_object_modifiers(d, ob_s);
            out.push(BlendObjectRecord {
                name,
                object_type,
                old_ptr: b.old_ptr,
                data_ptr,
                transform: Transform {
                    location: loc.map(|v| v as f64),
                    rotation_euler: rot.map(|v| v as f64),
                    scale: scale.map(|v| v as f64),
                },
                modifiers,
            });
        }
        out
    }

    fn extract_object_modifiers(&self, ob_data: &[u8], _ob_s: &SdnaStruct) -> Vec<(String, i32)> {
        let mut out = Vec::new();
        let Some(first_off) = self.sdna.field_path_offset("Object", "modifiers.first") else { return out };
        let Some(md_s) = self.sdna.get_struct("ModifierData") else { return out };
        let next_off = md_s.field_offset("next").unwrap_or(0);
        let type_off = md_s.field_offset("type").unwrap_or(16);
        let name_off = md_s.field_offset("name").unwrap_or(28);
        let le = self.header.little_endian;

        let mut ptr = self.read_ptr(ob_data, first_off);
        let mut guard = 0usize;
        while ptr != 0 && guard < 128 {
            guard += 1;
            let Some(mb) = self.block_by_ptr(ptr) else { break };
            let Some(md) = self.block_slice(mb) else { break };
            let mtype = read_i32(md, type_off, le).unwrap_or(0);
            let mname = self.read_cstr_at(md, name_off, 64);
            out.push((mname, mtype));
            ptr = self.read_ptr(md, next_off);
        }
        out
    }

    pub fn extract_camera_details(&self) -> Vec<BlendCameraRecord> {
        let Some(cs) = self.sdna.get_struct("Camera") else { return Vec::new() };
        let le = self.header.little_endian;
        self.blocks.iter().filter(|b| b.code == "CA").filter_map(|b| {
            let d = self.block_slice(b)?;
            Some(BlendCameraRecord {
                name: self.read_id_name(d),
                lens_mm: cs.field_offset("lens").and_then(|o| read_f32(d, o, le)).unwrap_or(50.0),
                sensor_x_mm: cs.field_offset("sensor_x").and_then(|o| read_f32(d, o, le)).unwrap_or(36.0),
                clip_start: cs.field_offset("clip_start").and_then(|o| read_f32(d, o, le)).unwrap_or(0.1),
                clip_end: cs.field_offset("clip_end").and_then(|o| read_f32(d, o, le)).unwrap_or(1000.0),
            })
        }).collect()
    }

    pub fn extract_light_details(&self) -> Vec<BlendLightRecord> {
        let Some(ls) = self.sdna.get_struct("Light").or_else(|| self.sdna.get_struct("Lamp")) else { return Vec::new() };
        let le = self.header.little_endian;
        self.blocks.iter().filter(|b| b.code == "LA").filter_map(|b| {
            let d = self.block_slice(b)?;
            Some(BlendLightRecord {
                name: self.read_id_name(d),
                light_type: ls.field_offset("type").and_then(|o| read_i16(d, o, le)).unwrap_or(0),
                energy: ls.field_offset("energy_new").or_else(|| ls.field_offset("energy")).and_then(|o| read_f32(d, o, le)).unwrap_or(10.0),
                color: [
                    ls.field_offset("r").and_then(|o| read_f32(d, o, le)).unwrap_or(1.0),
                    ls.field_offset("g").and_then(|o| read_f32(d, o, le)).unwrap_or(1.0),
                    ls.field_offset("b").and_then(|o| read_f32(d, o, le)).unwrap_or(1.0),
                ],
            })
        }).collect()
    }

    pub fn extract_material_details(&self) -> Vec<BlendMaterialRecord> {
        let Some(ms) = self.sdna.get_struct("Material") else { return Vec::new() };
        let le = self.header.little_endian;
        self.blocks.iter().filter(|b| b.code == "MA").filter_map(|b| {
            let d = self.block_slice(b)?;
            Some(BlendMaterialRecord {
                name: self.read_id_name(d),
                base_color: [
                    ms.field_offset("r").and_then(|o| read_f32(d, o, le)).unwrap_or(0.8),
                    ms.field_offset("g").and_then(|o| read_f32(d, o, le)).unwrap_or(0.8),
                    ms.field_offset("b").and_then(|o| read_f32(d, o, le)).unwrap_or(0.8),
                ],
                metallic: ms.field_offset("metallic").and_then(|o| read_f32(d, o, le)).unwrap_or(0.0),
                roughness: ms.field_offset("roughness").and_then(|o| read_f32(d, o, le)).unwrap_or(0.5),
            })
        }).collect()
    }

    pub fn extract_scene_details(&self) -> Vec<BlendSceneRecord> {
        let le = self.header.little_endian;
        let off_sfra = self.sdna.field_path_offset("Scene", "r.sfra");
        let off_efra = self.sdna.field_path_offset("Scene", "r.efra");
        let off_cfra = self.sdna.field_path_offset("Scene", "r.cfra");
        let off_fps = self.sdna.field_path_offset("Scene", "r.frs_sec");
        let off_x = self.sdna.field_path_offset("Scene", "r.xsch");
        let off_y = self.sdna.field_path_offset("Scene", "r.ysch");
        self.blocks.iter().filter(|b| b.code == "SC").filter_map(|b| {
            let d = self.block_slice(b)?;
            Some(BlendSceneRecord {
                name: self.read_id_name(d),
                frame_start: off_sfra.and_then(|o| read_i32(d, o, le)).unwrap_or(1),
                frame_end: off_efra.and_then(|o| read_i32(d, o, le)).unwrap_or(250),
                frame_current: off_cfra.and_then(|o| read_i32(d, o, le)).unwrap_or(1),
                fps: off_fps.and_then(|o| read_i16(d, o, le)).unwrap_or(24),
                res_x: off_x.and_then(|o| read_i32(d, o, le)).unwrap_or(1920),
                res_y: off_y.and_then(|o| read_i32(d, o, le)).unwrap_or(1080),
            })
        }).collect()
    }

    pub fn extract_meshes(&self) -> Vec<BlendMeshRecord> {
        let Some(me_s) = self.sdna.get_struct("Mesh") else {
            return Vec::new();
        };
        let le = self.header.little_endian;
        // Blender may serialize several owners' temporary DATA structures at the
        // same old address. Each ID's directly following DATA records form a local
        // address space. A shared payload outside it is usable only if unambiguous.
        let mut ambiguous = std::collections::BTreeSet::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if b.code == "DATA" && self.block_by_old_ptr.get(&b.old_ptr) != Some(&i) {
                ambiguous.insert(b.old_ptr);
            }
        }
        let mut out = Vec::new();
        for (index, b) in self.blocks.iter().enumerate() {
            if b.code != "ME" {
                continue;
            }
            let Some(d) = self.block_slice(b) else { continue };
            let name = self.read_id_name(d);
            let totvert = me_s.field_offset("totvert").or_else(|| me_s.field_offset("verts_num")).and_then(|o| read_i32(d, o, le)).unwrap_or(0);
            let totedge = me_s.field_offset("totedge").or_else(|| me_s.field_offset("edges_num")).and_then(|o| read_i32(d, o, le)).unwrap_or(0);
            let totpoly = me_s.field_offset("totpoly").or_else(|| me_s.field_offset("faces_num")).and_then(|o| read_i32(d, o, le)).unwrap_or(0);
            let totloop = me_s.field_offset("totloop").or_else(|| me_s.field_offset("corners_num")).and_then(|o| read_i32(d, o, le)).unwrap_or(0);

            let local: BTreeMap<_, _> = self.blocks[index + 1..].iter()
                .take_while(|direct| direct.code == "DATA")
                .map(|direct| (direct.old_ptr, direct)).collect();
            let data_by_ptr = |p: u64| {
                if p == 0 { return None; }
                local.get(&p).copied().or_else(|| {
                    if ambiguous.contains(&p) { None }
                    else { self.block_by_ptr(p).filter(|direct| direct.code == "DATA") }
                })
            };
            let (mesh, storage_source) = self.extract_mesh_geometry_v5(&data_by_ptr, &name, d, me_s, totvert, totedge, totpoly, totloop);
            let (mesh, storage_source,totedge,totpoly,totloop)=if mesh.is_none(){
                if let Some(m)=self.legacy_mesh_direct(&name,d,me_s,totvert.max(0) as usize){
                    let ne=m.edges.len() as i32;let nf=m.faces.len() as i32;
                    let nl=m.faces.iter().map(|f|f.vertices.len()).sum::<usize>() as i32;
                    (Some(m),"Direct legacy MVert + MFace or MPoly/MLoop".to_string(),ne,nf,nl)
                }else{(mesh,storage_source,totedge,totpoly,totloop)}
            }else{(mesh,storage_source,totedge,totpoly,totloop)};
            out.push(BlendMeshRecord {
                name,
                old_ptr: b.old_ptr,
                totvert,
                totedge,
                totpoly,
                totloop,
                storage_source,
                mesh,
            });
        }
        out
    }

    fn extract_mesh_geometry_v5<'a>(
        &'a self,
        data_by_ptr: &dyn Fn(u64) -> Option<&'a BHead>,
        name: &str,
        me_data: &[u8],
        me_s: &SdnaStruct,
        totvert: i32,
        _totedge: i32,
        totpoly: i32,
        totloop: i32,
    ) -> (Option<Mesh>, String) {
        let le = self.header.little_endian;

        // Read face_offset_indices (totpoly + 1 int32s)
        let poly_off_ptr = me_s
            .field_offset("poly_offset_indices")
            .or_else(|| me_s.field_offset("face_offset_indices"))
            .map(|o| self.read_ptr(me_data, o))
            .unwrap_or(0);
        let poly_offsets: Vec<i32> = if let Some(pb) = data_by_ptr(poly_off_ptr) {
            if let Some(ps) = self.block_slice(pb) {
                (0..=(totpoly.max(0) as usize))
                    .filter_map(|i| read_i32(ps, i * 4, le))
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        // Try Blender 5.x AttributeStorage first
        if let Some(attrs_off) = self.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes") {
            let num_off = self.sdna.field_path_offset("Mesh", "attribute_storage.dna_attributes_num");
            let attrs_ptr = self.read_ptr(me_data, attrs_off);
            let attrs_num = num_off.and_then(|o| read_i32(me_data, o, le)).unwrap_or(0).max(0) as usize;
            if attrs_ptr != 0 && attrs_num > 0 {
                if let (Some(ab), Some(attr_s), Some(arr_s)) = (
                    data_by_ptr(attrs_ptr),
                    self.sdna.get_struct("Attribute"),
                    self.sdna.get_struct("AttributeArray"),
                ) {
                    if let Some(ab_data) = self.block_slice(ab) {
                        let stride = attr_s.size;
                        let name_off = attr_s.field_offset("name").unwrap_or(0);
                        let data_off = attr_s.field_offset("data").unwrap_or(16);
                        let arr_data_off = arr_s.field_offset("data").unwrap_or(0);
                        let arr_size_off = arr_s.field_offset("size").unwrap_or(16);

                        let mut positions: Vec<[f64; 3]> = Vec::new();
                        let mut edges: Vec<[u32; 2]> = Vec::new();
                        let mut corner_verts: Vec<u32> = Vec::new();
                        let mut uvs = Vec::new();
                        let mut sharp = Vec::new();
                        let mut materials = Vec::new();

                        for i in 0..attrs_num {
                            let base = i * stride;
                            if base + stride > ab_data.len() {
                                break;
                            }
                            let nptr = self.read_ptr(ab_data, base + name_off);
                            let dptr = self.read_ptr(ab_data, base + data_off);
                            let attr_name = if let Some(nb) = data_by_ptr(nptr) {
                                self.read_cstr_at(&self.raw, nb.data_offset, nb.len)
                            } else {
                                continue;
                            };
                            let Some(arr_b) = data_by_ptr(dptr) else { continue };
                            let Some(arr_bytes) = self.block_slice(arr_b) else { continue };
                            let payload_ptr = self.read_ptr(arr_bytes, arr_data_off);
                            let count = read_i64(arr_bytes, arr_size_off, le).unwrap_or(0).max(0) as usize;
                            let Some(pay_b) = data_by_ptr(payload_ptr) else { continue };
                            let Some(pay) = self.block_slice(pay_b) else { continue };

                            let kind=read_i16(ab_data,base+attr_s.field_offset("data_type").unwrap_or(8),le);
                            let domain=ab_data.get(base+attr_s.field_offset("domain").unwrap_or(10)).copied();
                            match attr_name.as_str() {
                                "position" => {
                                    let n = count.min(totvert.max(0) as usize);
                                    for vi in 0..n {
                                        if let Some(p) = read_f32x3(pay, vi * 12, le) {
                                            positions.push([p[0] as f64, p[1] as f64, p[2] as f64]);
                                        }
                                    }
                                }
                                ".edge_verts" => {
                                    for ei in 0..count.min(pay.len()/8) {
                                        if let (Some(a), Some(b)) = (read_i32(pay, ei * 8, le), read_i32(pay, ei * 8 + 4, le)) {
                                            if a >= 0 && b >= 0 {
                                                edges.push([a as u32, b as u32]);
                                            }
                                        }
                                    }
                                }
                                ".corner_vert" => {
                                    let n = count.min(totloop.max(0) as usize);
                                    for li in 0..n {
                                        if let Some(v) = read_i32(pay, li * 4, le) {
                                            if v >= 0 {
                                                corner_verts.push(v as u32);
                                            }
                                        }
                                    }
                                }
                                "material_index" if kind==Some(3) && domain==Some(2) && count<=pay.len()/4 => {
                                    materials=(0..count).map(|k|read_i32(pay,k*4,le).unwrap_or(0).max(0) as u32).collect();
                                }
                                "sharp_face" if kind==Some(0) && domain==Some(2) && count<=pay.len() => {
                                    sharp=pay[..count].to_vec();
                                }
                                _ if kind==Some(6) && domain==Some(3) && count==totloop.max(0) as usize && count<=pay.len()/8 => {
                                    let coords:Vec<_>=(0..count).map(|k|[
                                        read_f32(pay,k*8,le).unwrap(), read_f32(pay,k*8+4,le).unwrap()
                                    ]).collect();
                                    uvs.push((attr_name,coords));
                                }
                                _ => {}
                            }
                        }

                        if !positions.is_empty() && poly_offsets.len() == (totpoly.max(0) as usize + 1) && !corner_verts.is_empty() {
                            let mut faces = Vec::with_capacity(totpoly.max(0) as usize);
                            for fi in 0..(totpoly.max(0) as usize) {
                                let start = poly_offsets[fi].max(0) as usize;
                                let end = poly_offsets[fi + 1].max(0) as usize;
                                if end <= corner_verts.len() && end >= start + 3 {
                                    faces.push(Face {
                                        vertices: corner_verts[start..end].to_vec(),
                                        material_index: materials.get(fi).copied().unwrap_or(0),
                                        smooth: sharp.get(fi).copied().unwrap_or(0)==0,
                                    });
                                }
                            }
                            let mut m = Mesh::new(name, positions, faces);
                            self.read_deform_groups(data_by_ptr,me_data,&mut m);
                            for (name,coords) in uvs {
                                let rows: Vec<_>=poly_offsets.windows(2).filter_map(|p| {
                                    let row=coords.get(p[0] as usize..p[1] as usize)?;
                                    (row.len()>=3).then(||row.to_vec())
                                }).collect();
                                if rows.len()==m.faces.len(){
                                    m.uv_layers.push(aether_geometry::UvLayer{name,face_corner_uvs:rows});
                                }
                            }
                            m.source_precision = aether_core::NumericPrecision::F32;
                            if !edges.is_empty() {
                                m.edges = edges;
                            }
                            return (Some(m), "AttributeStorage (Blender 5.x)".to_string());
                        }
                    }
                }
            }
        }

        (None, "Unsupported or empty mesh storage".to_string())
    }

    pub fn extract_named_blocks(&self, block_code: &str) -> Vec<BlendNamedBlock> {
        let mut out = Vec::new();
        for b in &self.blocks {
            if b.code != block_code {
                continue;
            }
            let Some(d) = self.block_slice(b) else { continue };
            out.push(BlendNamedBlock {
                code: block_code.to_string(),
                name: self.read_id_name(d),
                old_ptr: b.old_ptr,
            });
        }
        out
    }

    pub fn summary(&self) -> BlendFileSummary {
        let mut counts = BTreeMap::new();
        for b in &self.blocks {
            *counts.entry(b.code.clone()).or_insert(0) += 1;
        }
        BlendFileSummary {
            header: self.header.clone(),
            block_count: self.blocks.len(),
            block_code_counts: counts,
            sdna_name_count: self.sdna.names.len(),
            sdna_type_count: self.sdna.types.len(),
            sdna_struct_count: self.sdna.structs.len(),
            objects: self.extract_objects(),
            meshes: self.extract_meshes(),
            cameras: self.extract_named_blocks("CA"),
            camera_details: self.extract_camera_details(),
            lights: self.extract_named_blocks("LA"),
            light_details: self.extract_light_details(),
            materials: self.extract_named_blocks("MA"),
            material_details: self.extract_material_details(),
            armatures: self.extract_named_blocks("AR"),
            actions: self.extract_named_blocks("AC"),
            node_trees: self.extract_named_blocks("NT"),
            scenes: self.extract_named_blocks("SC"),
            scene_details: self.extract_scene_details(),
        }
    }
}

fn decompress_if_needed(bytes: &[u8]) -> Result<(Vec<u8>, String), AetherError> {
    if bytes.starts_with(b"BLENDER") {
        return Ok((bytes.to_vec(), "none".to_string()));
    }
    // Older compressed .blend files use gzip/DEFLATE. Decode concatenated members
    // natively with CRC/trailer validation and a cumulative allocation limit.
    if bytes.starts_with(&[0x1f,0x8b]){
        const MAX_LEGACY_BYTES:usize=512*1024*1024;
        let mut out=Vec::new();let mut offset=0;
        while offset<bytes.len(){
            let decoded=miniz_nrp::decompress_with(&bytes[offset..],miniz_nrp::Format::Gzip,MAX_LEGACY_BYTES-out.len())
                .map_err(|e|AetherError::ParseError(format!("Invalid or oversized legacy gzip stream: {e}")))?;
            if decoded.bytes_read==0||decoded.bytes_read>bytes.len()-offset{return Err(AetherError::ParseError("Invalid gzip member boundary".into()));}
            offset+=decoded.bytes_read;out.extend(decoded.data);
        }
        if !out.starts_with(b"BLENDER"){return Err(AetherError::ParseError("Gzip payload is not a .blend file".into()));}
        return Ok((out,"gzip".to_string()));
    }
    // Zstandard frame magic: 0xFD2FB528 (little-endian: 28 B5 2F FD).
    // Blender 5.x writes multiple concatenated Zstd frames (seekable Zstd) + optional skippable index frame.
    if bytes.len() >= 4 && bytes[0..4] == [0x28, 0xB5, 0x2F, 0xFD] {
        let mut cursor = std::io::Cursor::new(bytes);
        let mut out = Vec::new();
        while (cursor.position() as usize) + 4 <= bytes.len() {
            let pos = cursor.position() as usize;
            let magic = u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
            if magic == 0xFD2F_B528 {
                let mut decoder = ruzstd::decoding::StreamingDecoder::new(&mut cursor)
                    .map_err(|e| AetherError::ParseError(format!("Zstd init failed at {pos}: {e}")))?;
                decoder
                    .read_to_end(&mut out)
                    .map_err(|e| AetherError::ParseError(format!("Zstd decode failed at {pos}: {e}")))?;
            } else if (0x184D_2A50..=0x184D_2A5F).contains(&magic) && pos + 8 <= bytes.len() {
                // Skip Zstd skippable frame (e.g. Blender seek table metadata)
                let frame_len = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
                let next_pos = pos
                    .checked_add(8)
                    .and_then(|x| x.checked_add(frame_len))
                    .ok_or_else(|| AetherError::ParseError("Zstd skippable frame overflow".into()))?;
                if next_pos > bytes.len() {
                    return Err(AetherError::ParseError("Truncated Zstd skippable frame".into()));
                }
                cursor.set_position(next_pos as u64);
            } else {
                break;
            }
        }
        return Ok((out, "zstd".to_string()));
    }
    Err(AetherError::ParseError(
        "Unrecognized .blend signature (expected BLENDER or Zstd frame magic)".into(),
    ))
}

fn parse_header(raw: &[u8], compressed: String) -> Result<BlendHeader, AetherError> {
    if raw.len() < 12 || !raw.starts_with(b"BLENDER") {
        return Err(AetherError::ParseError("Invalid BLENDER header magic".into()));
    }
    // Legacy 12-byte format (BLEND_FILE_FORMAT_VERSION_0)
    if raw[7] == b'_' || raw[7] == b'-' {
        let pointer_size = if raw[7] == b'_' { 4 } else { 8 };
        let little_endian = match raw[8] {
            b'v' => true,
            b'V' => false,
            _ => return Err(AetherError::ParseError("Invalid endian marker in header".into())),
        };
        let ver_s = std::str::from_utf8(&raw[9..12])
            .map_err(|_| AetherError::ParseError("Invalid version digits".into()))?;
        let file_version = ver_s
            .parse::<u32>()
            .map_err(|_| AetherError::ParseError(format!("Invalid file version: {ver_s}")))?;
        let bhead_format = if pointer_size == 4 {
            BHeadFormat::BHead4
        } else {
            BHeadFormat::SmallBHead8
        };
        return Ok(BlendHeader {
            file_format_version: 0,
            pointer_size,
            little_endian,
            file_version,
            bhead_format,
            compressed,
            header_bytes: 12,
        });
    }
    // Modern 17-byte format (BLEND_FILE_FORMAT_VERSION_1, Blender 5.x)
    if raw.len() < 17 {
        return Err(AetherError::ParseError("Truncated BLENDER17 header".into()));
    }
    let h_size_s = std::str::from_utf8(&raw[7..9])
        .map_err(|_| AetherError::ParseError("Invalid header size".into()))?;
    if h_size_s != "17" || raw[9] != b'-' || raw[12] != b'v' {
        return Err(AetherError::ParseError("Unsupported BLENDER header layout".into()));
    }
    let fmt_s = std::str::from_utf8(&raw[10..12])
        .map_err(|_| AetherError::ParseError("Invalid format version".into()))?;
    let file_format_version = fmt_s
        .parse::<u8>()
        .map_err(|_| AetherError::ParseError("Invalid format version digits".into()))?;
    if file_format_version != 1 {
        return Err(AetherError::ParseError(format!("Unsupported blend format version {file_format_version}")));
    }
    let ver_s = std::str::from_utf8(&raw[13..17])
        .map_err(|_| AetherError::ParseError("Invalid 4-digit version".into()))?;
    let file_version = ver_s
        .parse::<u32>()
        .map_err(|_| AetherError::ParseError(format!("Invalid file version: {ver_s}")))?;
    Ok(BlendHeader {
        file_format_version,
        pointer_size: 8,
        little_endian: true,
        file_version,
        bhead_format: BHeadFormat::LargeBHead8,
        compressed,
        header_bytes: 17,
    })
}

fn parse_bheads(raw: &[u8], header: &BlendHeader) -> Result<(Vec<BHead>, BTreeMap<u64, usize>), AetherError> {
    let le = header.little_endian;
    let mut off = header.header_bytes;
    let mut blocks = Vec::new();
    let mut by_ptr = BTreeMap::new();

    while off < raw.len() {
        let (code_bytes, sdna_nr, old_ptr, blen, nr, head_size) = match header.bhead_format {
            BHeadFormat::BHead4 => {
                if off + 20 > raw.len() { break; }
                let code = &raw[off..off + 4];
                let raw_len = read_i32(raw, off + 4, le).unwrap_or(-1);
                let len = usize::try_from(raw_len)
                    .map_err(|_| AetherError::ParseError("Negative BHead4 length".into()))?;
                let old = read_u32(raw, off + 8, le).unwrap_or(0) as u64;
                let sdna = read_i32(raw, off + 12, le).unwrap_or(0);
                let nr = read_i32(raw, off + 16, le).unwrap_or(0) as i64;
                (code, sdna, old, len, nr, 20)
            }
            BHeadFormat::SmallBHead8 => {
                if off + 24 > raw.len() { break; }
                let code = &raw[off..off + 4];
                let raw_len = read_i32(raw, off + 4, le).unwrap_or(-1);
                let len = usize::try_from(raw_len)
                    .map_err(|_| AetherError::ParseError("Negative SmallBHead8 length".into()))?;
                let old = read_u64(raw, off + 8, le).unwrap_or(0);
                let sdna = read_i32(raw, off + 16, le).unwrap_or(0);
                let nr = read_i32(raw, off + 20, le).unwrap_or(0) as i64;
                (code, sdna, old, len, nr, 24)
            }
            BHeadFormat::LargeBHead8 => {
                if off + 32 > raw.len() { break; }
                let code = &raw[off..off + 4];
                let sdna = read_i32(raw, off + 4, le).unwrap_or(0);
                let old = read_u64(raw, off + 8, le).unwrap_or(0);
                let raw_len = read_i64(raw, off + 16, le).unwrap_or(-1);
                let len = usize::try_from(raw_len)
                    .map_err(|_| AetherError::ParseError("Negative LargeBHead8 length".into()))?;
                let nr = read_i64(raw, off + 24, le).unwrap_or(0);
                (code, sdna, old, len, nr, 32)
            }
        };
        let end_pos = code_bytes.iter().position(|&b| b == 0).unwrap_or(4);
        let code = String::from_utf8_lossy(&code_bytes[..end_pos]).into_owned();
        let data_offset = off + head_size;
        let idx = blocks.len();
        if old_ptr != 0 {
            by_ptr.insert(old_ptr, idx);
        }
        blocks.push(BHead {
            code: code.clone(),
            sdna_nr,
            old_ptr,
            len: blen,
            nr,
            data_offset,
        });
        if code == "ENDB" {
            break;
        }
        off = data_offset
            .checked_add(blen)
            .ok_or_else(|| AetherError::ParseError("BHead length overflow".into()))?;
    }
    Ok((blocks, by_ptr))
}

fn parse_sdna(d: &[u8], pointer_size: usize, le: bool) -> Result<SdnaSchema, AetherError> {
    if d.len() < 12 || &d[0..4] != b"SDNA" {
        return Err(AetherError::ParseError("Invalid SDNA magic".into()));
    }
    let mut p = 4usize;

    let read_cstr_list = |tag: &[u8; 4], pos: &mut usize| -> Result<Vec<String>, AetherError> {
        let tag_end = pos
            .checked_add(4)
            .ok_or_else(|| AetherError::ParseError("SDNA offset overflow".into()))?;
        if d.get(*pos..tag_end) != Some(tag) {
            return Err(AetherError::ParseError(format!(
                "Expected SDNA tag {}",
                String::from_utf8_lossy(tag)
            )));
        }
        *pos = tag_end;
        let raw_count = read_i32(d, *pos, le)
            .ok_or_else(|| AetherError::ParseError("Truncated SDNA count".into()))?;
        let count = usize::try_from(raw_count)
            .map_err(|_| AetherError::ParseError("Negative SDNA count".into()))?;
        *pos = pos
            .checked_add(4)
            .ok_or_else(|| AetherError::ParseError("SDNA offset overflow".into()))?;
        if *pos > d.len() || count > d.len() - *pos {
            return Err(AetherError::ParseError("SDNA string count exceeds block".into()));
        }
        let mut list = Vec::with_capacity(count);
        for _ in 0..count {
            let tail = d
                .get(*pos..)
                .ok_or_else(|| AetherError::ParseError("Truncated SDNA string table".into()))?;
            let end = tail
                .iter()
                .position(|&b| b == 0)
                .ok_or_else(|| AetherError::ParseError("Unterminated SDNA string".into()))?
                + *pos;
            list.push(String::from_utf8_lossy(&d[*pos..end]).into_owned());
            *pos = end + 1;
        }
        *pos = (*pos + 3) & !3;
        if *pos > d.len() {
            return Err(AetherError::ParseError("Truncated SDNA alignment padding".into()));
        }
        Ok(list)
    };

    let names = read_cstr_list(b"NAME", &mut p)?;
    let types = read_cstr_list(b"TYPE", &mut p)?;

    if d.get(p..p + 4) != Some(b"TLEN") {
        return Err(AetherError::ParseError("Expected SDNA tag TLEN".into()));
    }
    p += 4;
    let mut type_lens = Vec::with_capacity(types.len());
    for _ in 0..types.len() {
        let l = read_u16(d, p, le).ok_or_else(|| AetherError::ParseError("Truncated TLEN".into()))?;
        type_lens.push(l);
        p += 2;
    }
    p = (p + 3) & !3;

    if d.get(p..p + 4) != Some(b"STRC") {
        return Err(AetherError::ParseError("Expected SDNA tag STRC".into()));
    }
    p += 4;
    let n_structs = read_i32(d, p, le)
        .ok_or_else(|| AetherError::ParseError("Truncated STRC count".into()))?
        .max(0) as usize;
    p += 4;

    let mut structs = Vec::with_capacity(n_structs);
    let mut struct_by_name = BTreeMap::new();
    for _ in 0..n_structs {
        let ti = read_u16(d, p, le).ok_or_else(|| AetherError::ParseError("Truncated struct type index".into()))? as usize;
        let nf = read_u16(d, p + 2, le).ok_or_else(|| AetherError::ParseError("Truncated struct field count".into()))? as usize;
        p += 4;
        let mut fields = Vec::with_capacity(nf);
        let mut field_off = 0usize;
        for _ in 0..nf {
            let fti = read_u16(d, p, le).ok_or_else(|| AetherError::ParseError("Truncated field type index".into()))? as usize;
            let fni = read_u16(d, p + 2, le).ok_or_else(|| AetherError::ParseError("Truncated field name index".into()))? as usize;
            p += 4;
            let type_name = types.get(fti).cloned().unwrap_or_default();
            let raw_name = names.get(fni).cloned().unwrap_or_default();
            let (field_name, is_ptr, array_mul) = parse_sdna_member_name(&raw_name)?;
            let elem_sz = if is_ptr {
                pointer_size
            } else {
                type_lens.get(fti).copied().unwrap_or(0) as usize
            };
            let size = elem_sz
                .checked_mul(array_mul)
                .ok_or_else(|| AetherError::ParseError("SDNA field size overflow".into()))?;
            fields.push(SdnaField {
                type_name,
                raw_name,
                field_name,
                offset: field_off,
                size,
                is_pointer: is_ptr,
            });
            field_off = field_off
                .checked_add(size)
                .ok_or_else(|| AetherError::ParseError("SDNA struct offset overflow".into()))?;
        }
        let sname = types.get(ti).cloned().unwrap_or_default();
        let ssize = type_lens.get(ti).copied().unwrap_or(0) as usize;
        struct_by_name.insert(sname.clone(), structs.len());
        structs.push(SdnaStruct {
            name: sname,
            size: ssize,
            fields,
        });
    }

    Ok(SdnaSchema {
        names,
        types,
        type_lens,
        structs,
        struct_by_name,
    })
}

fn parse_sdna_member_name(raw: &str) -> Result<(String, bool, usize), AetherError> {
    let is_ptr = raw.starts_with('*') || raw.starts_with("(*");
    let mut mul = 1usize;
    let mut rest = raw;
    while let Some(lb) = rest.find('[') {
        if let Some(rb) = rest[lb..].find(']') {
            if let Ok(dim) = rest[lb + 1..lb + rb].parse::<usize>() {
                mul = mul
                    .checked_mul(dim)
                    .ok_or_else(|| AetherError::ParseError("SDNA array dimension overflow".into()))?;
            }
            rest = &rest[lb + rb + 1..];
        } else {
            break;
        }
    }
    let clean = raw
        .split('[')
        .next()
        .unwrap_or(raw)
        .trim_start_matches('*')
        .trim_start_matches('(')
        .trim_start_matches('*')
        .split(')')
        .next()
        .unwrap_or(raw)
        .to_string();
    Ok((clean, is_ptr, mul))
}

fn read_u16(b: &[u8], off: usize, le: bool) -> Option<u16> {
    let s: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(if le { u16::from_le_bytes(s) } else { u16::from_be_bytes(s) })
}

fn read_i16(b: &[u8], off: usize, le: bool) -> Option<i16> {
    let s: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(if le { i16::from_le_bytes(s) } else { i16::from_be_bytes(s) })
}

fn read_i32(b: &[u8], off: usize, le: bool) -> Option<i32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(if le { i32::from_le_bytes(s) } else { i32::from_be_bytes(s) })
}

fn read_u32(b: &[u8], off: usize, le: bool) -> Option<u32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
}

fn read_i64(b: &[u8], off: usize, le: bool) -> Option<i64> {
    let s: [u8; 8] = b.get(off..off + 8)?.try_into().ok()?;
    Some(if le { i64::from_le_bytes(s) } else { i64::from_be_bytes(s) })
}

fn read_u64(b: &[u8], off: usize, le: bool) -> Option<u64> {
    let s: [u8; 8] = b.get(off..off + 8)?.try_into().ok()?;
    Some(if le { u64::from_le_bytes(s) } else { u64::from_be_bytes(s) })
}

fn read_f32(b: &[u8], off: usize, le: bool) -> Option<f32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(if le { f32::from_le_bytes(s) } else { f32::from_be_bytes(s) })
}

fn read_f32x3(b: &[u8], off: usize, le: bool) -> Option<[f32; 3]> {
    let f = |o: usize| -> Option<f32> {
        let s: [u8; 4] = b.get(o..o + 4)?.try_into().ok()?;
        Some(if le { f32::from_le_bytes(s) } else { f32::from_be_bytes(s) })
    };
    Some([f(off)?, f(off + 4)?, f(off + 8)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_real_blender_5_2_2_zstd_blend_file() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("ref_cube_522.blend");
        if !p.exists() {
            panic!("Missing reference blend file: {}", p.display());
        }
        let bf = BlendFile::open(&p).expect("parse Blender 5.2.2 zstd .blend");
        assert_eq!(bf.header.compressed, "zstd");
        assert_eq!(bf.header.file_format_version, 1);
        assert_eq!(bf.header.file_version, 502);
        assert_eq!(bf.header.bhead_format, BHeadFormat::LargeBHead8);
        assert!(bf.sdna.structs.len() > 900);

        let objects = bf.extract_objects();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].name, "Cube");

        let meshes = bf.extract_meshes();
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].totvert, 8);
        assert_eq!(meshes[0].totedge, 12);
        assert_eq!(meshes[0].totpoly, 6);
        let mesh = meshes[0].mesh.as_ref().expect("real AttributeStorage mesh extracted purely in Rust");
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.edges.len(), 12);
        assert_eq!(mesh.faces.len(), 6);
        assert!((mesh.signed_volume() - 8.0).abs() < 1e-6);
        assert!((mesh.surface_area() - 24.0).abs() < 1e-6);
    }

    #[test]
    fn extract_blend_thumbnail_handles_real_and_synthetic_test_block() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("ref_cube_522.blend");
        let mut bf = BlendFile::open(&p).expect("open ref_cube_522.blend");
        if let Some(t) = extract_blend_thumbnail(&bf) {
            assert!(t.width > 0 && t.height > 0);
            assert_eq!(t.rgba.len(), (t.width as usize) * (t.height as usize) * 4);
        }
        // Synthetic 2x2 RGBA8 TEST block round-trip check
        let mut payload = Vec::new();
        payload.extend_from_slice(&2i32.to_le_bytes());
        payload.extend_from_slice(&2i32.to_le_bytes());
        payload.extend_from_slice(&[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
        let off = bf.raw.len();
        let len = payload.len();
        bf.raw.extend_from_slice(&payload);
        bf.blocks.retain(|b| b.code != "TEST");
        bf.blocks.push(BHead {
            code: "TEST".into(),
            sdna_nr: 0,
            old_ptr: 0,
            len,
            nr: 1,
            data_offset: off,
        });
        let thumb = extract_blend_thumbnail(&bf).expect("synthetic TEST block parsed");
        assert_eq!((thumb.width, thumb.height), (2, 2));
        assert_eq!(&thumb.rgba[0..4], &[255, 0, 0, 255]);
    }
}

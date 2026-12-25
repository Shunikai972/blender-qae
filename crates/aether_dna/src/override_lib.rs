//! Pure-Rust `.blend` library (`LI`) and library override (`ID.override_library`) reader.

use crate::BlendFile;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendLibraryRecord {
    pub name: String,
    pub filepath: String,
    pub old_ptr: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendOverrideRecord {
    pub id_code: String,
    pub id_name: String,
    pub old_ptr: u64,
    pub override_ptr: u64,
    pub reference_ptr: u64,
    pub property_links_present: bool,
}

impl BlendFile {
    /// Extract linked library records (`LI` blocks) using SDNA field offsets.
    pub fn extract_libraries(&self) -> Vec<BlendLibraryRecord> {
        let Some(li_s) = self.sdna.get_struct("Library") else {
            return Vec::new();
        };
        let off_path = li_s.field_offset("filepath").or_else(|| li_s.field_offset("name"));
        let mut out = Vec::new();
        for b in &self.blocks {
            if b.code != "LI" {
                continue;
            }
            let Some(d) = self.block_slice(b) else { continue };
            let name = self.read_id_name(d);
            let filepath = off_path
                .map(|o| self.read_cstr_at(d, o, d.len().saturating_sub(o).min(1024)))
                .unwrap_or_default();
            out.push(BlendLibraryRecord { name, filepath, old_ptr: b.old_ptr });
        }
        out
    }

    /// Extract all datablocks carrying a non-null `ID.override_library` (`IDOverrideLibrary*`).
    pub fn extract_library_overrides(&self) -> Vec<BlendOverrideRecord> {
        let Some(id_s) = self.sdna.get_struct("ID") else {
            return Vec::new();
        };
        let Some(ov_off) = id_s.field_offset("override_library") else {
            return Vec::new();
        };
        let ov_s = self.sdna.get_struct("IDOverrideLibrary");
        let ref_off = ov_s.and_then(|s| s.field_offset("reference"));
        let props_off = ov_s.and_then(|s| s.field_offset("properties"));
        let mut out = Vec::new();
        for b in &self.blocks {
            if b.code.len() != 2 || b.code == "EN" || b.code == "DN" {
                continue;
            }
            let Some(d) = self.block_slice(b) else { continue };
            if d.len() < ov_off + self.header.pointer_size as usize {
                continue;
            }
            let ov_ptr = self.read_ptr(d, ov_off);
            if ov_ptr == 0 {
                continue;
            }
            let Some(ov_blk) = self.block_by_ptr(ov_ptr) else { continue };
            let Some(ov_d) = self.block_slice(ov_blk) else { continue };
            let reference_ptr = ref_off.map(|o| self.read_ptr(ov_d, o)).unwrap_or(0);
            let property_links_present = props_off.map(|o| self.read_ptr(ov_d, o) != 0).unwrap_or(false);
            out.push(BlendOverrideRecord {
                id_code: b.code.clone(),
                id_name: self.read_id_name(d),
                old_ptr: b.old_ptr,
                override_ptr: ov_ptr,
                reference_ptr,
                property_links_present,
            });
        }
        out
    }
}

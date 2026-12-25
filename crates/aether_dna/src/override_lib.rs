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

/// Complete authored RNA property/operation records (without evaluating override callbacks).
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct BlendOverrideDetails {
    pub id_code:String,pub id_name:String,pub old_ptr:u64,
    pub reference_name:String,pub reference_ptr:u64,pub hierarchy_root_ptr:u64,
    pub properties:Vec<BlendOverrideProperty>,
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct BlendOverrideProperty {
    pub path:String,pub operations:Vec<BlendOverrideOperation>,
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct BlendOverrideOperation {
    pub operation:String,pub raw_operation:i16,pub reference_index:i32,pub local_index:i32,
    pub reference_name:String,pub local_name:String,
}
use crate::{SdnaStruct,AetherError,read_i16,read_i32};
fn invalid()->AetherError{AetherError::ParseError("Invalid or unresolved library override list".into())}
impl BlendFile {
    fn override_data(&self,ptr:u64,kind:&str)->Result<&[u8],AetherError>{
        let b=self.block_by_ptr(ptr).ok_or_else(invalid)?;
        let ty=self.sdna.structs.get(usize::try_from(b.sdna_nr).map_err(|_|invalid())?).ok_or_else(invalid)?;
        if ty.name!=kind{return Err(invalid());}
        let s=self.block_slice(b).ok_or_else(invalid)?;
        if s.len()<ty.size{return Err(invalid());}Ok(s)
    }
    fn override_string(&self,ptr:u64)->Result<String,AetherError>{
        if ptr==0{return Ok(String::new());}
        let b=self.block_by_ptr(ptr).ok_or_else(invalid)?;
        let s=self.block_slice(b).ok_or_else(invalid)?;
        let end=s.iter().position(|&b|b==0).ok_or_else(invalid)?;
        if end>65536{return Err(invalid());}
        String::from_utf8(s[..end].to_vec()).map_err(|_|invalid())
    }
    fn override_ptr(&self,d:&[u8],s:&SdnaStruct,n:&str)->Result<u64,AetherError>{
        let off=s.field_offset(n).ok_or_else(invalid)?;
        if off.checked_add(self.header.pointer_size as usize).map_or(true,|j|j>d.len()){return Err(invalid());}
        Ok(self.read_ptr(d,off))
    }
    fn override_list(&self,d:&[u8],s:&SdnaStruct,n:&str,kind:&str)->Result<Vec<u64>,AetherError>{
        let off=s.field_offset(n).ok_or_else(invalid)?;
        let sz=self.header.pointer_size as usize;
        if off.checked_add(sz*2).map_or(true,|j|j>d.len()){return Err(invalid());}
        let mut cur=self.read_ptr(d,off);let last=self.read_ptr(d,off+sz);
        let ty=self.sdna.get_struct(kind).ok_or_else(invalid)?;let mut result=vec![];let mut visited=std::collections::BTreeSet::new();
        let mut prev=0;
        while cur!=0{
            if result.len()>100_000||!visited.insert(cur){return Err(invalid());}
            let row=self.override_data(cur,kind)?;
            if self.override_ptr(row,ty,"prev")?!=prev{return Err(invalid());}
            result.push(cur);prev=cur;cur=self.override_ptr(row,ty,"next")?;
        }
        if prev!=last{return Err(invalid());}Ok(result)
    }
    /// Read all local datablock library override operations from a genuine .blend SDNA layout.
    /// No implicit file access or execution of RNA callbacks is triggered.
    pub fn extract_override_details(&self)->Result<Vec<BlendOverrideDetails>,AetherError>{
        let id=self.sdna.get_struct("ID").ok_or_else(invalid)?;
        if id.field_offset("override_library").is_none(){return Ok(vec![]);}
        let over=self.sdna.get_struct("IDOverrideLibrary").ok_or_else(invalid)?;
        let prop=self.sdna.get_struct("IDOverrideLibraryProperty").ok_or_else(invalid)?;
        let op=self.sdna.get_struct("IDOverrideLibraryPropertyOperation").ok_or_else(invalid)?;
        let name=id.field("name").ok_or_else(invalid)?;
        let mut out=vec![];
        for b in &self.blocks{
            if b.code.len()!=2||b.code=="EN"||b.code=="DN"{continue;}
            let d=self.block_slice(b).ok_or_else(invalid)?;
            if d.len()<id.size{continue;}
            let ptr=self.override_ptr(d,id,"override_library")?;if ptr==0{continue;}
            let row=self.override_data(ptr,"IDOverrideLibrary")?;
            let reference_ptr=self.override_ptr(row,over,"reference")?;
            let rb=self.block_by_ptr(reference_ptr).ok_or_else(invalid)?;
            let rd=self.block_slice(rb).ok_or_else(invalid)?;
            let reference_name=self.read_cstr_at(rd,name.offset,name.size);
            let mut props=vec![];
            for pp in self.override_list(row,over,"properties","IDOverrideLibraryProperty")?{
                let p=self.override_data(pp,"IDOverrideLibraryProperty")?;
                let path=self.override_string(self.override_ptr(p,prop,"rna_path")?)?;
                let mut operations=vec![];
                for oo in self.override_list(p,prop,"operations","IDOverrideLibraryPropertyOperation")?{
                    let o=self.override_data(oo,"IDOverrideLibraryPropertyOperation")?;
                    let raw=read_i16(o,op.field_offset("operation").ok_or_else(invalid)?,self.header.little_endian).ok_or_else(invalid)?;
                    let operation=match raw{0=>"NOOP",1=>"REPLACE",101=>"ADD",102=>"SUBTRACT",103=>"MULTIPLY",201=>"INSERT_AFTER",202=>"INSERT_BEFORE",255=>"CUSTOM",_=>"UNKNOWN"}.into();
                    let index=|p:&str|read_i32(o,op.field_offset(p).ok_or_else(invalid)?,self.header.little_endian).ok_or_else(invalid);
                    operations.push(BlendOverrideOperation{operation,raw_operation:raw,
                        reference_index:index("subitem_reference_index")?,local_index:index("subitem_local_index")?,
                        reference_name:self.override_string(self.override_ptr(o,op,"subitem_reference_name")?)?,
                        local_name:self.override_string(self.override_ptr(o,op,"subitem_local_name")?)?});
                }
                props.push(BlendOverrideProperty{path,operations});
            }
            out.push(BlendOverrideDetails{id_code:b.code.clone(),id_name:self.read_cstr_at(d,name.offset,name.size),old_ptr:b.old_ptr,
                hierarchy_root_ptr:self.override_ptr(row,over,"hierarchy_root")?,reference_name,reference_ptr,properties:props});
        }
        Ok(out)
    }
}

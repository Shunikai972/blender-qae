//! Transactional scene persistence and explicit checked load.
use crate::Scene;
use aether_core::AetherError;
use std::collections::BTreeSet;
use std::fs::{File,OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64,Ordering};
fn io(e:impl ToString)->AetherError {AetherError::IoError(e.to_string())}
fn invalid(e:&str)->AetherError {AetherError::InvalidInput(e.into())}
static TEMP_NONCE:AtomicU64=AtomicU64::new(0);

impl Scene{
    pub fn validate_datablocks(&self)->Result<(),AetherError>{
        if self.schema_version!="aether.scene/0.1"||!self.frame.is_finite()||!self.fps.is_finite()||self.fps<=0.{
            return Err(invalid("Invalid scene schema or clock"))
        }
        let mut identities=BTreeSet::from([self.id.0]);
        let mut meshes=std::collections::BTreeMap::new();
        let mut max=self.id.0;
        for (&id,o) in &self.objects{
            if id!=o.id||id.0==0||!identities.insert(id.0)||o.mesh_id.0==0{
                return Err(invalid("Invalid object identity"))
            }
            if o.source_mesh.vertices.iter().flatten().any(|v|!v.is_finite())||
                o.source_mesh.faces.iter().flat_map(|f|&f.vertices).any(|&v|v as usize>=o.source_mesh.vertices.len())||
                o.source_mesh.edges.iter().flatten().any(|&v|v as usize>=o.source_mesh.vertices.len()){
                return Err(invalid("Invalid mesh vertex or topology index"))
            }
            let serialized=serde_json::to_vec(&o.source_mesh).map_err(io)?;
            if let Some(old)=meshes.insert(o.mesh_id,serialized.clone()){
                if old!=serialized{return Err(invalid("Inconsistent shared source datablock"))}
            }
            // Also validates hierarchy and finite world transform.
            self.object_world_matrix(id)?;
            max=max.max(id.0).max(o.mesh_id.0);
            for modifier in &o.modifiers{
                if modifier.id.0==0||!identities.insert(modifier.id.0){return Err(invalid("Invalid modifier identity"))}
                max=max.max(modifier.id.0);
            }
        }
        for id in meshes.keys(){
            if !identities.insert(id.0){return Err(invalid("Overlapping mesh/object identity"))}
        }
        if self.allocator.peek_next()<=max||self.allocator.peek_next()==u64::MAX{return Err(invalid("ID allocator collision or exhaustion"))}
        if self.edit_selections.keys().any(|id|!self.objects.contains_key(id)){return Err(invalid("Dangling selection"))}
        self.validate_object_constraints()?;Ok(())
    }
    /// Serialize in memory then write/sync a fresh sibling, rename only on success.
    /// No preexisting file is removed by this function; concurrent writers use
    /// distinct siblings. Last successful rename wins for the named scene path.
    pub fn save_json_atomic(&self,path:&Path)->Result<(),AetherError>{
        self.validate_object_constraints()?;
        write_json_atomic(self,path)
    }
    pub fn load_json_checked(path:&Path,max_bytes:u64)->Result<Self,AetherError>{
        let scene:Scene=read_json_bounded(path,max_bytes)?;
        scene.validate_datablocks()?;
        Ok(scene)
    }
}

/// Shared atomic file path for validated scene and frame documents.
pub(crate) fn write_json_atomic<T:serde::Serialize>(document:&T,path:&Path)->Result<(),AetherError>{
    let content=serde_json::to_vec_pretty(document).map_err(io)?;
        let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||Path::new("."));
        std::fs::create_dir_all(parent).map_err(io)?;
        let fname=path.file_name().ok_or_else(||invalid("Invalid scene output path"))?;
        let (temp,mut file)=loop{
            let nonce=TEMP_NONCE.fetch_add(1,Ordering::Relaxed);
            let name=format!(".{}.{}.{}.writing",fname.to_string_lossy(),std::process::id(),nonce);
            let temp=parent.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&temp){
                Ok(f)=>break(temp,f),
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
                Err(e)=>return Err(io(e)),
            }
        };
        let res=(||{
            file.write_all(&content).map_err(io)?;
            file.sync_all().map_err(io)?;
            drop(file);
            std::fs::rename(&temp,path).map_err(io)?;
            // Directory sync is available on POSIX; Windows rename remains atomic,
            // filesystem/power-loss durability is platform-dependent.
            #[cfg(unix)] { File::open(parent).and_then(|d|d.sync_all()).map_err(io)?; }
            Ok(())
        })();
        if res.is_err(){let _=std::fs::remove_file(&temp);}
        res
    }

pub(crate) fn read_json_bounded<T:serde::de::DeserializeOwned>(path:&Path,max_bytes:u64)->Result<T,AetherError>{
        use std::io::Read;
        if max_bytes==0||max_bytes>2_147_483_648{return Err(invalid("Invalid scene byte budget"))}
        let mut content=Vec::new();
        File::open(path).map_err(io)?.take(max_bytes+1).read_to_end(&mut content).map_err(io)?;
        if content.len() as u64>max_bytes{return Err(invalid("Scene byte budget exceeded"))}
        serde_json::from_slice(&content).map_err(io)
}

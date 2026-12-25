//! Explicit STL file-drop subset. Fixed native decoder only, workspace-confined
//! regular files, bounded parsing, all-or-nothing publication and editor undo.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{Mesh,Face};
use aether_scene::Scene;
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use std::fs::{self,File};
use std::io::Read;
use std::path::{Path,Component};

pub const OPERATORS:&[&str]=&["wm.drop_import_file"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("DROP_IMPORT")
}
const MAX_FILES:usize=8;
const MAX_BYTES:usize=32*1024*1024;
const MAX_TRIS:usize=500_000;
#[derive(Debug,Clone)]
struct Shot{scene:Scene,selected:BTreeSet<String>,outliner:BTreeSet<String>}
#[derive(Debug,Clone)]
struct Step{before:Shot,after:Shot}
#[derive(Debug,Clone,Default)]
pub struct DropHistory{undo:Vec<Step>,redo:Vec<Step>}
fn shot(e:&AetherEngine)->Shot{
    Shot{scene:e.scene.clone(),selected:e.w152.selected_objects.clone(),outliner:e.w149.outliner.selected_objects.clone()}
}
fn apply(e:&mut AetherEngine,s:Shot){
    e.scene=s.scene;e.w152.selected_objects=s.selected;e.w149.outliner.selected_objects=s.outliner;
}
fn equal(e:&AetherEngine,s:&Shot)->Result<bool,AetherError>{
    let current=serde_json::to_vec(&e.scene).map_err(|x|err(x.to_string()))?;
    let expected=serde_json::to_vec(&s.scene).map_err(|x|err(x.to_string()))?;
    Ok(current==expected&&e.w152.selected_objects==s.selected&&e.w149.outliner.selected_objects==s.outliner)
}
fn err(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}
fn io_error(x:std::io::Error)->AetherError{AetherError::IoError(x.to_string())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected drop parameter object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unknown drop parameter {k}")))}
    }Ok(())
}
fn one_name(v:&Value)->Result<&str,AetherError>{
    keys(v,&["name"])?;
    let name=v["name"].as_str().filter(|s|!s.is_empty()&&s.len()<=255)
        .ok_or_else(||err("Dropped file needs a regular single basename"))?;
    if name.contains([':','/','\\','\0']) || !matches!(Path::new(name).components().next(),Some(Component::Normal(_)))
        ||Path::new(name).components().count()!=1 || name.ends_with(['.',' ']){
        return Err(err("Dropped basename traversal or device path refused"))
    }
    Ok(name)
}
fn read_stl(root:&Path,dir:&Path,name:&str,budget:usize)->Result<Vec<u8>,AetherError>{
    if !Path::new(name).extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("stl")){
        return Err(err("Only explicit binary STL drops supported"))
    }
    let complete=fs::canonicalize(dir.join(name)).map_err(io_error)?;
    if !complete.starts_with(root){return Err(err("Canonical dropped path escapes workspace"))}
    if !fs::metadata(&complete).map_err(io_error)?.is_file(){return Err(err("Dropped path is not a regular file"))}
    let mut b=Vec::new();
    let mut f=File::open(&complete).map_err(io_error)?.take((budget+1) as u64);
    f.read_to_end(&mut b).map_err(io_error)?;
    if b.len()>budget{return Err(err("Dropped STL exceeds byte budget"))}
    if b.len()<84{return Err(err("Truncated binary STL"))}
    let count=u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
    if count==0||count>MAX_TRIS||84usize.checked_add(count.checked_mul(50).ok_or_else(||err("STL count overflow"))?)!=Some(b.len()){
        return Err(err("STL must be a complete bounded binary triangle file"))
    }
    Ok(b)
}
fn choose_name(base:&str,used:&BTreeSet<String>)->Result<String,AetherError>{
    if base.is_empty()||base.len()>63{return Err(err("Invalid portable imported object name"))}
    if !used.contains(base){return Ok(base.into())}
    let prefix=base.rsplit_once('.').filter(|(_,s)|s.len()>=3&&s.chars().all(|c|c.is_ascii_digit())).map_or(base,|(p,_)|p);
    for i in 1..=99999{
        let n=format!("{prefix}.{i:03}");
        if n.len()>63{return Err(err("Imported unique name exceeds limit"))}
        if !used.contains(&n){return Ok(n)}
    }
    Err(err("Imported name allocation failed"))
}
/// The parser is the existing native IO kernel. Blender's default STLMeshHelper
/// merges identical coordinate vertices, drops duplicate triangles (permutation
/// independent) and repeated-index degenerates, preserving first insertion.
fn weld_stl(bytes:&[u8],name:&str)->Result<Mesh,AetherError>{
    let raw=aether_io::import_stl_binary(bytes,name)?;
    let mut positions=Vec::new();let mut map=BTreeMap::<[u64;3],u32>::new();let mut indices=Vec::with_capacity(raw.vertices.len());
    for v in raw.vertices{
        if v.iter().any(|x|!x.is_finite()){return Err(err("Non-finite STL coordinate"))}
        let key=v.map(|x|if x==0.0{0}else{x.to_bits()});
        let idx=if let Some(&i)=map.get(&key){i}else{
            let i=u32::try_from(positions.len()).map_err(|_|err("STL vertex index overflow"))?;
            positions.push(v);map.insert(key,i);i
        };
        indices.push(idx);
    }
    let mut faces=Vec::new();let mut seen=BTreeSet::new();
    for f in raw.faces{
        let mut tri=[0u32;3];
        for (i,&j) in f.vertices.iter().enumerate(){tri[i]=indices[j as usize];}
        let mut canon=tri;canon.sort_unstable();
        if canon[0]==canon[1]||canon[1]==canon[2]||!seen.insert(canon){continue}
        faces.push(Face{vertices:tri.to_vec(),material_index:0,smooth:false});
    }
    if faces.is_empty(){return Err(err("STL has no non-degenerate triangles"))}
    Ok(Mesh::new(name,positions,faces))
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    if e.tx.is_active(){return Err(err("Drop history unavailable during outer scene transaction"))}
    let undo=id=="ed.undo";
    let h=&e.w151.w2_drop_history;
    let s=if undo{h.undo.last()}else{h.redo.last()}.cloned().ok_or_else(||err("Drop import history empty"))?;
    let (expect,restore)=if undo{(&s.after,s.before.clone())}else{(&s.before,s.after.clone())};
    if !equal(e,expect)?{return Err(err("Drop import history stale after unrelated edits"))}
    apply(e,restore);let h=&mut e.w151.w2_drop_history;
    if undo{h.undo.pop();h.redo.push(s);}else{h.redo.pop();h.undo.push(s);}
    Ok(json!({"op":id,"editor":"DROP_IMPORT","restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported W2 drop operator"))}
    keys(p,&["directory","files"])?;
    if e.tx.is_active(){return Err(err("Drop import needs its own atomic editor history; finish outer transaction"))}
    let directory=p.get("directory").and_then(Value::as_str).ok_or_else(||err("No headless implementation: wm.drop_import_file without explicit workspace directory/files"))?;
    let files=p.get("files").and_then(Value::as_array).filter(|v|!v.is_empty()&&v.len()<=MAX_FILES)
        .ok_or_else(||err("Dropped files must be explicit, bounded and non-empty"))?;
    let root=fs::canonicalize(&e.repo_root).map_err(io_error)?;
    let dir=fs::canonicalize(crate::ops_wave151::resolve_workspace_path(&root,directory)?).map_err(io_error)?;
    if !dir.starts_with(&root)||!fs::metadata(&dir).map_err(io_error)?.is_dir(){return Err(err("Dropped directory escapes workspace or is not directory"))}
    let mut used:BTreeSet<String>=e.scene.objects.values().map(|o|o.name.clone()).collect();
    if used.len()!=e.scene.objects.len(){return Err(err("Scene contains ambiguous names"))}
    if e.scene.objects.values().try_fold(0usize,|n,o|n.checked_add(o.source_mesh.vertices.len())).is_none_or(|n|n>1_000_000){
        return Err(err("Drop import editor history source budget exceeded"))
    }
    let mut remaining=MAX_BYTES;let mut total_tri=0usize;let mut seen=BTreeSet::new();let mut parsed=Vec::new();
    for f in files{
        let basename=one_name(f)?;
        if !seen.insert(basename.to_ascii_lowercase()){return Err(err("Duplicate dropped file"))}
        let bytes=read_stl(&root,&dir,basename,remaining)?;
        remaining-=bytes.len();total_tri+=(bytes.len()-84)/50;
        if total_tri>MAX_TRIS{return Err(err("Drop import total triangle budget exceeded"))}
        let base=Path::new(basename).file_stem().and_then(|s|s.to_str()).ok_or_else(||err("Invalid file stem"))?;
        let name=choose_name(base,&used)?;used.insert(name.clone());
        let mesh=weld_stl(&bytes,&name)?;
        parsed.push((name,mesh));
    }
    // All files parsed before any mutation; no file-write or arbitrary process.
    let before=shot(e);let mut after=before.clone();
    let mut added=Vec::new();after.selected.clear();
    for (name,mesh) in parsed{
        let v=mesh.vertices.len();let f=mesh.faces.len();
        let oid=after.scene.add_object(&name,mesh,Default::default());
        // The pinned STL file-handler loops imports and resets selection for each file.
        after.selected.clear();
        after.selected.insert(name.clone());
        added.push(json!({"name":name,"id":oid.0,"vertices":v,"faces":f}));
    }
    after.outliner=after.selected.clone();
    apply(e,after.clone());
    let h=&mut e.w151.w2_drop_history;h.redo.clear();h.undo.push(Step{before,after});
    if h.undo.len()>2{h.undo.remove(0);}
    Ok(json!({"op":id,"objects":added,"selected":e.w152.selected_objects,"status":"FINISHED",
        "backend":"rust_native","limitations":"Binary STL workspace regular files only; no external file handlers"}))
}


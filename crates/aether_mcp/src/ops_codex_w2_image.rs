#![forbid(unsafe_code)]
//! Native session file-backed image editor. Canonical pixels stay in the
//! existing Wave142State.images map. File identity metadata references exactly
//! those pixels; no parallel image data store and no disk writes.
use crate::{AetherEngine,ops_codex_w2_png::{self,Pixels}};
use aether_core::AetherError;
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use std::path::{Path,PathBuf,Component};
const MAX_REGISTRY:usize=32;
const MAX_TOTAL_PIXELS:usize=2_097_152;
const MAX_HISTORY_BYTES:usize=96*1024*1024;
#[derive(Clone,Debug,PartialEq,Eq)]
struct Source{id:u64,relative:String,canonical:PathBuf,open_references:u32}
#[derive(Clone,Debug,Default,PartialEq)]
struct Shot{sources:BTreeMap<String,Source>,active:Option<String>,images:BTreeMap<String,Pixels>}
#[derive(Clone,Debug)]
struct Step{before:Shot,after:Shot}
#[derive(Clone,Debug,Default)]
pub struct ImageContext{sources:BTreeMap<String,Source>,active:Option<String>,next:u64,undo:Vec<Step>,redo:Vec<Step>}
impl ImageContext{
    pub fn file_bound(&self,name:&str)->bool{self.sources.contains_key(name)}
    pub fn active_name(&self)->Option<&str>{self.active.as_deref()}
}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected image operator argument object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported native image parameter {k}")))}
    }Ok(())
}
fn check_boolean(p:&Value,k:&str)->Result<(),AetherError>{
    if p.get(k).is_some_and(|v|!v.is_boolean()){Err(err(format!("{k} must be Boolean")))}else{Ok(())}
}
fn validate(s:&Shot)->Result<(),AetherError>{
    if s.sources.len()!=s.images.len()||s.sources.len()>MAX_REGISTRY||
        s.active.as_ref().is_some_and(|n|!s.sources.contains_key(n))||
        (!s.sources.is_empty()&&s.active.is_none()){
        return Err(err("Inconsistent native image context"))
    }
    let mut ids=BTreeSet::new();let mut paths=BTreeSet::new();let mut total=0usize;
    for (name,src) in &s.sources{
        if !ids.insert(src.id)||src.id==0||src.open_references==0||!paths.insert(&src.canonical){
            return Err(err("Ambiguous native file image identity"))
        }
        let (w,h,p,_)=s.images.get(name).ok_or_else(||err("Missing canonical image pixel buffer"))?;
        if *w==0||*h==0||(*w as usize).checked_mul(*h as usize)!=Some(p.len())||
            p.iter().flatten().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v)){
            return Err(err("Invalid canonical file image dimensions/pixels"))
        }
        total=total.checked_add(p.len()).ok_or_else(||err("Image pixel count overflow"))?;
        if total>MAX_TOTAL_PIXELS{return Err(err("Native image registry total pixel budget exceeded"))}
    }Ok(())
}
fn shot(e:&AetherEngine)->Result<Shot,AetherError>{
    let c=&e.w142.w2_image;
    let mut images=BTreeMap::new();let mut total=0usize;
    for name in c.sources.keys(){
        let p=e.w142.images.get(name).ok_or_else(||err("Stale native file image metadata"))?;
        total=total.checked_add(p.2.len()).ok_or_else(||err("Image budget overflow"))?;
        if total>MAX_TOTAL_PIXELS{return Err(err("Canonical image pixel budget exceeded"))}
        images.insert(name.clone(),p.clone());
    }
    let s=Shot{sources:c.sources.clone(),active:c.active.clone(),images};validate(&s)?;Ok(s)
}
fn size(s:&Shot)->usize{s.images.values().map(|p|p.2.len()*std::mem::size_of::<[f32;4]>()).sum()}
fn can_apply(e:&AetherEngine,s:&Shot)->Result<(),AetherError>{
    validate(s)?;
    if s.sources.keys().any(|n|e.w142.images.contains_key(n)&&!e.w142.w2_image.sources.contains_key(n)){
        return Err(err("Native image restore would overwrite unrelated data"))
    }Ok(())
}
fn apply(e:&mut AetherEngine,s:Shot){
    for name in e.w142.w2_image.sources.keys(){if !s.sources.contains_key(name){e.w142.images.remove(name);}}
    for (name,p) in s.images{e.w142.images.insert(name,p);}
    let c=&mut e.w142.w2_image;c.sources=s.sources;c.active=s.active;
}
fn remember(e:&mut AetherEngine,before:Shot,after:Shot,next:u64)->Result<bool,AetherError>{
    can_apply(e,&after)?;
    if before==after{return Ok(false)}
    let step_bytes=size(&before)+size(&after);if step_bytes>MAX_HISTORY_BYTES{return Err(err("Native image history step byte budget exceeded"))}
    apply(e,after.clone());
    let c=&mut e.w142.w2_image;c.next=next;c.redo.clear();c.undo.push(Step{before,after});
    while c.undo.len()>4||c.undo.iter().map(|s|size(&s.before)+size(&s.after)).sum::<usize>()>MAX_HISTORY_BYTES{c.undo.remove(0);}
    Ok(true)
}
pub fn explicit_history(id:&str,p:&Value)->bool{matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("IMAGE_EDITOR")}
pub fn supports_operator(id:&str)->bool{matches!(id,"image.open"|"image.open_images"|"image.reload"|"image.replace")}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;let undo=id=="ed.undo";
    let c=&e.w142.w2_image;
    let s=if undo{c.undo.last()}else{c.redo.last()}.cloned().ok_or_else(||err("Image editor history empty"))?;
    let (a,b)=if undo{(&s.after,&s.before)}else{(&s.before,&s.after)};
    if shot(e)?!=*a{return Err(err("Image editor history stale after untracked mutation"))}
    can_apply(e,b)?;apply(e,b.clone());
    let c=&mut e.w142.w2_image;if undo{c.undo.pop();c.redo.push(s);}else{c.redo.pop();c.undo.push(s);}
    Ok(json!({"op":id,"editor":"IMAGE_EDITOR","restored":true,"backend":"rust_native"}))
}
fn basename(name:&str)->Result<(),AetherError>{
    if name.is_empty()||name.len()>63||name.contains([':', '/', '\\', '\0'])||name.ends_with(['.',' '])||
        Path::new(name).components().count()!=1||!matches!(Path::new(name).components().next(),Some(Component::Normal(_))){
        return Err(err("Invalid explicit PNG basename"))
    }Ok(())
}
fn unique_name(base:&str,used:&BTreeSet<String>)->Result<String,AetherError>{
    basename(base)?;if !used.contains(base){return Ok(base.into())}
    let stem=base.rsplit_once('.').filter(|(_,s)|s.len()>=3&&s.chars().all(|c|c.is_ascii_digit())).map_or(base,|(p,_)|p);
    for i in 1..=99999{
        let n=format!("{stem}.{i:03}");
        if n.len()>63{return Err(err("Native unique image name exceeds budget"))}
        if !used.contains(&n){return Ok(n)}
    }Err(err("Native unique image names exhausted"))
}
fn open_all_paths(e:&AetherEngine,id:&str,p:&Value)->Result<Vec<String>,AetherError>{
    let mut out=Vec::new();
    if id=="image.open_images"{
        keys(p,&["directory","files","relative_path","use_sequence_detection","use_udim_detection"])?;
        for k in ["relative_path","use_sequence_detection","use_udim_detection"]{check_boolean(p,k)?}
        for k in ["use_sequence_detection","use_udim_detection"]{
            if p.get(k).and_then(Value::as_bool)!=Some(false){return Err(err("Explicit sequence and UDIM detection false required for bounded standalone PNG batch"))}
        }
        let dir=p.get("directory").and_then(Value::as_str).filter(|v|!v.is_empty()).ok_or_else(||err("Explicit image directory required"))?;
        crate::ops_wave151::resolve_workspace_path(&e.repo_root,dir)?;
        let rows=p.get("files").and_then(Value::as_array).filter(|v|v.len()<=16).ok_or_else(||err("Explicit bounded PNG file list required"))?;
        for r in rows{
            keys(r,&["name"])?;
            let n=r["name"].as_str().ok_or_else(||err("Explicit image basename required"))?;basename(n)?;
            let rel=Path::new(dir).join(n);out.push(rel.to_str().ok_or_else(||err("Image filename must be portable text"))?.into());
        }
    }else{
        keys(p,&["filepath","relative_path","use_sequence_detection","use_udim_detecting"])?;
        for k in ["relative_path","use_sequence_detection","use_udim_detecting"]{check_boolean(p,k)?}
        if p.get("use_sequence_detection").is_some_and(|v|v.as_bool()!=Some(false))||
           p.get("use_udim_detecting").is_some_and(|v|v.as_bool()!=Some(false)){return Err(err("Sequences/UDIM unsupported"))}
        out.push(p["filepath"].as_str().ok_or_else(||err("Explicit PNG filepath required"))?.into());
    }
    Ok(out)
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if e.tx.is_active(){return Err(err("Image editor cannot mix with active scene transaction"))}
    if explicit_history(id,p){return history(e,id,p)}
    let before=shot(e)?;let mut after=before.clone();let mut next=e.w142.w2_image.next;
    match id{
        "image.open"|"image.open_images"=>{
            let paths=open_all_paths(e,id,p)?;
            if paths.is_empty(){return Ok(json!({"op":id,"status":"CANCELLED","changed":false,"backend":"rust_native"}))}
            let mut used:BTreeSet<_>=e.w142.images.keys().cloned().collect();
            for rel in paths{
                let path=ops_codex_w2_png::path(&e.repo_root,&rel)?;
                if let Some((name,source))=after.sources.iter_mut().find(|(_,s)|s.canonical==path){
                    source.open_references=source.open_references.checked_add(1).ok_or_else(||err("Image open reference overflow"))?;
                    after.active=Some(name.clone());continue;
                }
                let base=Path::new(&rel).file_name().and_then(|n|n.to_str()).ok_or_else(||err("Invalid image basename"))?;
                let name=unique_name(base,&used)?;
                let (pixels,canonical)=ops_codex_w2_png::load(&e.repo_root,&rel)?;
                next=next.checked_add(1).ok_or_else(||err("Image identity space exhausted"))?;
                after.sources.insert(name.clone(),Source{id:next,relative:rel,canonical,open_references:1});
                after.images.insert(name.clone(),pixels);used.insert(name.clone());after.active=Some(name);validate(&after)?;
            }
        }
        "image.reload"|"image.replace"=>{
            if id=="image.replace"{keys(p,&["filepath","relative_path","use_multiview"])?;check_boolean(p,"relative_path")?;check_boolean(p,"use_multiview")?;
                if p.get("use_multiview")==Some(&json!(true)){return Err(err("Multiview image replacement unsupported"))}
            }else{keys(p,&[])?;}
            let n=after.active.clone().ok_or_else(||err("No actual active file image"))?;
            let old=after.sources.get(&n).unwrap();
            let rel=if id=="image.reload"{old.relative.clone()}else{p["filepath"].as_str().ok_or_else(||err("Explicit replacement filepath required"))?.into()};
            if after.images[&n].3{return Err(err("Packed image reload/replace requires an actual unpack context"))}
            let (pixels,canonical)=ops_codex_w2_png::load(&e.repo_root,&rel)?;
            if after.sources.iter().any(|(name,src)|name!=&n&&src.canonical==canonical){
                return Err(err("Replacement would make canonical active source identity ambiguous"))
            }
            let source=after.sources.get_mut(&n).unwrap();source.relative=rel;source.canonical=canonical;
            after.images.insert(n,pixels);
        }
        _=>return Err(err("Unsupported native file image operation"))
    }
    let changed=remember(e,before,after,next)?;
    Ok(json!({"op":id,"status":"FINISHED","changed":changed,"state":info(e,&json!({}))?,
        "backend":"rust_native","limits":"Session file images RGB/RGBA8 PNG only; canonical Wave142 pixel buffers, no disk writes or linked materials claim"}))
}
pub fn info(e:&AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&[])?;let s=shot(e)?;let c=&e.w142.w2_image;
    let rows:Vec<_>=s.sources.iter().map(|(name,src)|{
        let x=&s.images[name];
        json!({"id":src.id.to_string(),"name":name,"filepath":src.relative,"size":[x.0,x.1],
            "source":"FILE","open_references":src.open_references,"packed":x.3})
    }).collect();
    Ok(json!({"active":s.active,"images":rows,"undo_depth":c.undo.len(),"redo_depth":c.redo.len(),"backend":"rust_native",
        "limits":"Actual session-loaded file images and shared canonical pixel buffers; open references only, not global Blender ID users"}))
}
pub fn pixels(e:&AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["name"])?;
    let c=&e.w142.w2_image;
    let n=match p.get("name"){Some(v)=>v.as_str().ok_or_else(||err("Image name must be string"))?,None=>c.active_name().ok_or_else(||err("No active file image"))?};
    let src=c.sources.get(n).ok_or_else(||err("Native file image source absent"))?;
    let x=e.w142.images.get(n).ok_or_else(||err("Canonical image pixels absent"))?;
    if x.2.len()>65_536{return Err(err("Image pixel response budget exceeded"))}
    if (x.0 as usize).checked_mul(x.1 as usize)!=Some(x.2.len())||x.2.iter().flatten().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v)){
        return Err(err("Invalid canonical image pixels"))
    }
    Ok(json!({"id":src.id.to_string(),"name":n,"size":[x.0,x.1],"format":"RGBA_FLOAT_BOTTOM_UP","pixels":x.2,"backend":"rust_native"}))
}

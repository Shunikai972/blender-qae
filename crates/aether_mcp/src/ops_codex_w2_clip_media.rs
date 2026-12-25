//! Explicit native silent AVI movieclip source, shared decoder with VSE.
//! No external handlers, no image tracking/prefetch or arbitrary file system.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_sequencer::avi_w2::AviMovie;
use serde_json::{json,Value};
use std::path::{Path,Component};
use std::sync::Arc;
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ClipMedia{pub file:String,pub movie:Arc<AviMovie>,canonical:std::path::PathBuf}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected clip media parameters"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported clip media parameter {k}")))}
    }Ok(())
}
pub fn load(e:&AetherEngine,rel:&str)->Result<ClipMedia,AetherError>{
    let (movie,_,canonical)=crate::ops_codex_w2_movie::relative_avi(&e.repo_root,rel)?;
    Ok(ClipMedia{file:rel.into(),movie:Arc::new(movie),canonical})
}
pub fn open_source(e:&AetherEngine,p:&Value)->Result<(Option<ClipMedia>,String),AetherError>{
    keys(p,&["directory","files","relative_path","replace"])?;
    if p.get("relative_path").is_some_and(|v|!v.is_boolean())||p.get("replace").is_some_and(|v|!v.is_boolean()){
        return Err(err("relative_path/replace must be Boolean"))
    }
    let dir=p.get("directory").and_then(Value::as_str).ok_or_else(||err("No headless implementation: explicit workspace-relative directory and single AVI required"))?;
    crate::ops_wave151::resolve_workspace_path(&e.repo_root,dir)?;
    let files=p.get("files").and_then(Value::as_array).filter(|a|a.len()==1).ok_or_else(||err("Exactly one explicit bounded silent AVI file supported"))?;
    keys(&files[0],&["name"])?;
    let name=files[0]["name"].as_str().filter(|v|!v.is_empty()&&v.len()<=255).ok_or_else(||err("Explicit clip basename required"))?;
    if name.contains([':','/','\\','\0'])||Path::new(name).components().count()!=1||
        !matches!(Path::new(name).components().next(),Some(Component::Normal(_)))||name.ends_with(['.',' ']){
        return Err(err("Invalid clip basename/traversal/device path"))
    }
    let rel=Path::new(dir).join(name);
    let rel=rel.to_str().ok_or_else(||err("Clip path must be portable text"))?;
    let canonical=crate::ops_codex_w2_movie::workspace_avi_path(&e.repo_root,rel)?;
    let old=&e.w149.clip;
    if old.w2_media.as_ref().is_some_and(|m|m.canonical==canonical)&&old.active_clip==name{
        // Pinned Blender open reuses the loaded same-file datablock, retains
        // tracks, and does not reload cached source bytes implicitly.
        return Ok((None,name.into()))
    }
    if (old.w2_media.is_some()||!old.tracks.is_empty()||!old.plane_tracks.is_empty()||old.solved)
        &&p.get("replace").and_then(Value::as_bool)!=Some(true){
        return Err(err("Explicit replace:true required for an existing clip/tracking context"))
    }
    let media=load(e,rel)?;
    Ok((Some(media),name.into()))
}
pub fn reload_source(e:&AetherEngine,p:&Value)->Result<ClipMedia,AetherError>{
    keys(p,&[])?;
    let c=&e.w149.clip;let old=c.w2_media.as_ref().ok_or_else(||err("No headless implementation: actual loaded native clip source required"))?;
    if Path::new(&old.file).file_name().and_then(|v|v.to_str())!=Some(c.active_clip.as_str()){
        return Err(err("Clip source and active datablock name conflict"))
    }
    load(e,&old.file)
}
pub fn info(e:&AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&[])?;
    let c=&e.w149.clip;let a=c.w2_media.as_ref().ok_or_else(||err("Native clip source not loaded"))?;
    if Path::new(&a.file).file_name().and_then(|v|v.to_str())!=Some(c.active_clip.as_str()){
        return Err(err("Clip source and active datablock name conflict"))
    }
    let tracks:Vec<_>=c.tracks.iter().map(|t|{
        let markers:Vec<_>=t.markers.iter().map(|(&f,v)|json!([f,v])).collect();
        json!({"name":t.name,"markers":markers})
    }).collect();
    Ok(json!({"name":c.active_clip,"size":[a.movie.width,a.movie.height],"frame_duration":a.movie.frame_count(),"fps":a.movie.fps(),
        "frame_start":c.w2_frame_start,"tracks":tracks,"filepath":a.file,"backend":"rust_native","limits":"Native bounded silent active AVI clip; no tracking algorithm or datablock library parity"}))
}
pub fn frame(e:&AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["clip_frame"])?;
    let c=&e.w149.clip;let a=c.w2_media.as_ref().ok_or_else(||err("Native clip source not loaded"))?;
    if Path::new(&a.file).file_name().and_then(|v|v.to_str())!=Some(c.active_clip.as_str()){
        return Err(err("Clip source and active datablock name conflict"))
    }
    let f=p["clip_frame"].as_i64().filter(|&v|v>=1&&v<=1_048_574).ok_or_else(||err("Explicit 1-based clip source frame required"))?;
    let i=usize::try_from(f-1).map_err(|_|err("Clip source frame index overflow"))?;
    if (a.movie.width as usize)*(a.movie.height as usize)>1_000_000{return Err(err("Clip frame response pixel budget exceeded"))}
    let bytes=a.movie.rgb_frame(i,false).map_err(err)?;
    let digits=b"0123456789abcdef";let mut hex=String::with_capacity(bytes.len()*2);
    for b in bytes{hex.push(digits[(b>>4) as usize] as char);hex.push(digits[(b&15) as usize] as char);}
    Ok(json!({"name":c.active_clip,"clip_frame":f,"size":[a.movie.width,a.movie.height],"pixel_format":"RGB24_BOTTOM_UP","rgb_hex":hex,
        "backend":"rust_native","limits":"Raw decoded source only; no color transform/image tracking"}))
}


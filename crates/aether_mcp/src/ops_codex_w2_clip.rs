//! Native deterministic tracking settings transfer. No image tracking or media decoding implied.
use crate::{AetherEngine,ops_wave149_clip::ClipTrack,ops_codex_w2_clip_media::{self,ClipMedia}};
use aether_core::AetherError;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::collections::BTreeSet;

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackSettings{
    pub correlation_min:f32,pub frames_limit:u16,pub pattern_match:String,pub margin:u16,
    pub motion_model:String,pub use_brute:bool,pub use_normalization:bool,pub use_mask:bool,
    pub use_red_channel:bool,pub use_green_channel:bool,pub use_blue_channel:bool,pub weight:f32,
}
impl TrackSettings{
    pub fn validate(&self)->Result<(),AetherError>{
        if !(0.0..=1.0).contains(&self.correlation_min)||!(0.0..=1.0).contains(&self.weight)
            ||self.frames_limit>32767||self.margin>300||!matches!(self.pattern_match.as_str(),"KEYFRAME"|"PREV_FRAME")
            ||!matches!(self.motion_model.as_str(),"Perspective"|"Affine"|"LocRotScale"|"LocScale"|"LocRot"|"Loc"){
            return Err(err("Invalid tracking RNA settings"));
        }
        Ok(())
    }
}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkerWindow{pub pattern_corners:[[f32;2];4],pub search_min:[f32;2],pub search_max:[f32;2]}
impl MarkerWindow{
    pub fn validate(&self)->Result<(),AetherError>{
        if (0..2).any(|axis|!self.search_min[axis].is_finite()||!self.search_max[axis].is_finite()
            ||self.search_min[axis]>=self.search_max[axis]||self.pattern_corners.iter().any(|p|!p[axis].is_finite()
            ||p[axis]<self.search_min[axis]||p[axis]>self.search_max[axis])){
            return Err(err("Invalid marker search/pattern window"));
        }
        Ok(())
    }
}
fn err(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected clip parameter object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unknown clip parameter {k}")))}
    }Ok(())
}
pub const OPERATORS:&[&str]=&["clip.track_settings_to_track","clip.open","clip.reload"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("CLIP")
}
#[derive(Debug,Clone,PartialEq)]
struct Shot{
    clip:String,active:Option<String>,tracks:Vec<ClipTrack>,frame_start:i32,media:Option<ClipMedia>,
    mode:String,tracking_objects:Vec<String>,track_clipboard:Vec<ClipTrack>,plane_tracks:Vec<String>,
    stabilized_tracks:BTreeSet<String>,stabilized_rot_tracks:BTreeSet<String>,origin:[f64;3],solution_scale:f64,
    solved:bool,selection_locked:bool,filter_text:String,
}
#[derive(Debug,Clone)]
struct Step{before:Shot,after:Shot}
#[derive(Debug,Clone,Default)]
pub struct ClipHistory{undo:Vec<Step>,redo:Vec<Step>}
fn shot(e:&AetherEngine)->Result<Shot,AetherError>{
    let c=&e.w149.clip;
    if c.tracks.len()+c.track_clipboard.len()>10_000 ||
        c.tracks.iter().chain(&c.track_clipboard).try_fold(0usize,|n,t|n.checked_add(t.markers.len()).and_then(|v|v.checked_add(t.w2_marker_windows.len()))).is_none_or(|v|v>100_000){
        return Err(err("Clip state history track/marker budget exceeded"))
    }
    Ok(Shot{clip:c.active_clip.clone(),active:c.w2_active_track.clone(),tracks:c.tracks.clone(),frame_start:c.w2_frame_start,
        media:c.w2_media.clone(),mode:c.mode.clone(),tracking_objects:c.tracking_objects.clone(),track_clipboard:c.track_clipboard.clone(),
        plane_tracks:c.plane_tracks.clone(),stabilized_tracks:c.stabilized_tracks.clone(),stabilized_rot_tracks:c.stabilized_rot_tracks.clone(),
        origin:c.origin,solution_scale:c.solution_scale,solved:c.solved,selection_locked:c.selection_locked,filter_text:c.filter_text.clone()})
}
fn apply(e:&mut AetherEngine,s:Shot){
    let c=&mut e.w149.clip;c.active_clip=s.clip;c.w2_active_track=s.active;c.tracks=s.tracks;c.w2_frame_start=s.frame_start;
    c.w2_media=s.media;c.mode=s.mode;c.tracking_objects=s.tracking_objects;c.track_clipboard=s.track_clipboard;c.plane_tracks=s.plane_tracks;
    c.stabilized_tracks=s.stabilized_tracks;c.stabilized_rot_tracks=s.stabilized_rot_tracks;c.origin=s.origin;c.solution_scale=s.solution_scale;
    c.solved=s.solved;c.selection_locked=s.selection_locked;c.filter_text=s.filter_text;
}
fn remember(e:&mut AetherEngine,before:Shot,after:Shot)->bool{
    if before==after{return false}
    apply(e,after.clone());let h=&mut e.w149.clip.w2_history;
    h.redo.clear();h.undo.push(Step{before,after});if h.undo.len()>8{h.undo.remove(0);}
    true
}
/// Port the pinned BKE_tracking_marker_get binary search, including endpoint
/// clamping and exact=False fallback. This is not interpolation.
fn marker_key(t:&ClipTrack,frame:i32)->Result<i32,AetherError>{
    let keys:Vec<_>=t.markers.keys().copied().collect();
    if keys.is_empty(){return Err(err(format!("No markers on track {}",t.name)))}
    let mut left=0isize;let mut right=keys.len() as isize;
    while left<right{
        let mid=(left+right)/2;
        let f=keys[mid as usize];
        if f==frame{return Ok(f)}
        if f<frame{left=mid+1}else{right=mid-1}
    }
    Ok(keys[right.clamp(0,keys.len() as isize-1) as usize])
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    if e.tx.is_active(){return Err(err("Clip editor history cannot mix with scene transaction"))}
    let undo=id=="ed.undo";
    let h=&e.w149.clip.w2_history;
    let s=if undo{h.undo.last()}else{h.redo.last()}.cloned().ok_or_else(||err("Clip editor history empty"))?;
    let (expect,restore)=if undo{(&s.after,s.before.clone())}else{(&s.before,s.after.clone())};
    if shot(e)?!=*expect{return Err(err("Clip editor history stale"))}
    apply(e,restore);let h=&mut e.w149.clip.w2_history;
    if undo{h.undo.pop();h.redo.push(s);}else{h.redo.pop();h.undo.push(s);}
    Ok(json!({"op":id,"editor":"CLIP","restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported W2 clip operator"))}
    if e.tx.is_active(){return Err(err("Clip editor operation cannot mix with scene transaction"))}
    if matches!(id,"clip.open"|"clip.reload"){return media_operation(e,id,p)}
    keys(p,&["active_track","frame"])?;
    let c=&e.w149.clip;
    if c.mode!="TRACKING"||c.active_clip.is_empty()||c.tracks.is_empty(){return Err(err("No headless implementation: clip.track_settings_to_track without active tracking context"))}
    if c.tracks.len()>10_000{return Err(err("Tracking context exceeds track budget"))}
    let active=match p.get("active_track"){
        Some(v)=>v.as_str().ok_or_else(||err("active_track must be a name"))?,
        None=>c.w2_active_track.as_deref().ok_or_else(||err("No active tracking object/track"))?,
    }.to_owned();
    let frame=match p.get("frame"){
        Some(v)=>v.as_i64().and_then(|v|i32::try_from(v).ok()).ok_or_else(||err("frame must be a clip-frame integer"))?,
        None=>{
            let f=e.scene.frame.floor();
            if !f.is_finite()||f<(i32::MIN as f64)||f>(i32::MAX as f64){return Err(err("Invalid scene frame"))}
            (f as i32).checked_sub(c.w2_frame_start).and_then(|v|v.checked_add(1)).ok_or_else(||err("Clip frame overflow"))?
        }
    };
    let mut names=BTreeSet::new();
    if c.tracks.iter().any(|t|!names.insert(&t.name)){return Err(err("Ambiguous track names"))}
    let source=c.tracks.iter().find(|t|t.name==active).ok_or_else(||err("Active tracking source not found"))?;
    let src_frame=marker_key(source,frame)?;
    let settings=source.w2_settings.clone().ok_or_else(||err("Active track settings not initialized"))?;
    settings.validate()?;
    let window=source.w2_marker_windows.get(&src_frame).cloned().ok_or_else(||err("Active marker pattern/search window not initialized"))?;
    window.validate()?;
    let before=shot(e)?;let mut after=before.clone();
    let mut targets=Vec::new();
    for t in after.tracks.iter_mut().filter(|t|t.selected&&t.name!=active){
        let key=marker_key(t,frame)?;
        t.w2_settings=Some(settings.clone());
        t.w2_marker_windows.insert(key,window.clone());
        targets.push((t.name.clone(),key));
    }
    let changed=remember(e,before,after);
    Ok(json!({"op":id,"active_track":active,"source_frame":src_frame,"targets":targets,
        "changed":changed,"status":"FINISHED","backend":"rust_native"}))
}


fn media_operation(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if e.tx.is_active(){return Err(err("Clip media session editor history cannot mix with scene transaction"))}
    if e.w149.clip.mode!="TRACKING"{return Err(err("Explicit clip TRACKING editor mode required"))}
    let before=shot(e)?;
    let mut after=before.clone();
    if id=="clip.open"{
        let (media,name)=ops_codex_w2_clip_media::open_source(e,p)?;
        if let Some(media)=media{
            after.clip=name;after.media=Some(media);after.frame_start=1;after.active=None;
            // New active Clip datablock owns its own tracking state; editor-level
            // clipboard/mode/filter remain unchanged. Entire old state is restorable.
            after.tracks.clear();after.tracking_objects=vec!["Camera".into()];after.plane_tracks.clear();
            after.stabilized_tracks.clear();after.stabilized_rot_tracks.clear();
            after.origin=[0.0;3];after.solution_scale=1.0;after.solved=false;
        }
    }else{
        // Decode candidate bytes completely before publishing. Markers/settings
        // stay attached to the same actual clip identity.
        after.media=Some(ops_codex_w2_clip_media::reload_source(e,p)?);
    }
    let changed=remember(e,before,after);
    Ok(json!({"op":id,"status":"FINISHED","changed":changed,"state":ops_codex_w2_clip_media::info(e,&json!({}))?,
        "backend":"rust_native","limits":"Native bounded silent AVI source, reload/undo memory only; never writes source media"}))
}
pub fn media_tool(e:&AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if id=="clip.media_info"{
        let mut v=ops_codex_w2_clip_media::info(e,p)?;
        v["undo_depth"]=json!(e.w149.clip.w2_history.undo.len());v["redo_depth"]=json!(e.w149.clip.w2_history.redo.len());
        return Ok(v)
    }
    if id=="clip.media_frame"{return ops_codex_w2_clip_media::frame(e,p)}
    Err(err("Unknown clip media tool"))
}

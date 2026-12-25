//! Native deterministic tracking settings transfer. No image tracking or media decoding implied.
use crate::{AetherEngine,ops_wave149_clip::ClipTrack};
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
pub const OPERATORS:&[&str]=&["clip.track_settings_to_track"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("CLIP")
}
#[derive(Debug,Clone,PartialEq)]
struct Shot{clip:String,active:Option<String>,tracks:Vec<ClipTrack>,frame_start:i32}
#[derive(Debug,Clone)]
struct Step{before:Shot,after:Shot}
#[derive(Debug,Clone,Default)]
pub struct ClipHistory{undo:Vec<Step>,redo:Vec<Step>}
fn shot(e:&AetherEngine)->Shot{
    let c=&e.w149.clip;Shot{clip:c.active_clip.clone(),active:c.w2_active_track.clone(),tracks:c.tracks.clone(),frame_start:c.w2_frame_start}
}
fn apply(e:&mut AetherEngine,s:Shot){
    e.w149.clip.tracks=s.tracks;e.w149.clip.w2_active_track=s.active;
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
    let undo=id=="ed.undo";
    let h=&e.w149.clip.w2_history;
    let s=if undo{h.undo.last()}else{h.redo.last()}.cloned().ok_or_else(||err("Clip editor history empty"))?;
    let (expect,restore)=if undo{(&s.after,s.before.clone())}else{(&s.before,s.after.clone())};
    if shot(e)!=*expect{return Err(err("Clip editor history stale"))}
    apply(e,restore);let h=&mut e.w149.clip.w2_history;
    if undo{h.undo.pop();h.redo.push(s);}else{h.redo.pop();h.undo.push(s);}
    Ok(json!({"op":id,"editor":"CLIP","restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported W2 clip operator"))}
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
    let before=shot(e);let mut after=before.clone();
    let mut targets=Vec::new();
    for t in after.tracks.iter_mut().filter(|t|t.selected&&t.name!=active){
        let key=marker_key(t,frame)?;
        t.w2_settings=Some(settings.clone());
        t.w2_marker_windows.insert(key,window.clone());
        targets.push((t.name.clone(),key));
    }
    let changed=after!=before;
    if changed{
        apply(e,after.clone());
        let h=&mut e.w149.clip.w2_history;
        h.redo.clear();h.undo.push(Step{before,after});
        if h.undo.len()>8{h.undo.remove(0);}
    }
    Ok(json!({"op":id,"active_track":active,"source_frame":src_frame,"targets":targets,
        "changed":changed,"status":"FINISHED","backend":"rust_native"}))
}


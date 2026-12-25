//! Explicit VSE duplicate/slide subset with guarded session-local undo/redo.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_sequencer::SequenceTimeline;
use crate::ops_codex_w2_movie::{self,MovieRegistry};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const OPERATORS: &[&str] = &["sequencer.duplicate_move", "sequencer.duplicate_move_linked", "sequencer.select_handles", "sequencer.select_all", "sequencer.movie_strip_add", "sequencer.deinterlace_selected_movies"];
pub fn supports_operator(id: &str) -> bool { OPERATORS.contains(&id) }
pub fn explicit_history(id: &str, p: &Value) -> bool {
    matches!(id, "ed.undo" | "ed.redo") && p.get("editor").and_then(Value::as_str) == Some("SEQUENCER")
}
#[derive(Debug, Clone)]
struct Shot {
    timeline: SequenceTimeline,
    movies: MovieRegistry,
    selected: BTreeSet<String>,
    selected_legacy: BTreeSet<String>,
    left: BTreeSet<String>, right: BTreeSet<String>,
    advanced_state: Value,
}
#[derive(Debug, Clone)]
struct HistoryStep { before: Shot, after: Shot }
#[derive(Debug, Clone, Default)]
pub struct TimelineHistory { undo: Vec<HistoryStep>, redo: Vec<HistoryStep> }
fn advanced_state(engine:&AetherEngine)->Value{
    let mut value=serde_json::to_value(&engine.w143.seq).expect("Serializable VSE state");
    if let Some(o)=value.as_object_mut(){o.remove("selected_strips");o.remove("selected_left_handles");o.remove("selected_right_handles");}
    value
}
fn shot(engine: &AetherEngine) -> Shot {
    Shot { timeline: engine.sequencer.clone(), movies:engine.w143.seq.w2_movies.clone(), selected: engine.w143.seq.selected_strips.clone(),
        selected_legacy: engine.w163.selected_strips.clone(),left:engine.w143.seq.selected_left_handles.clone(),right:engine.w143.seq.selected_right_handles.clone(), advanced_state:advanced_state(engine) }
}
fn apply(engine: &mut AetherEngine, value: Shot) {
    engine.sequencer = value.timeline;
    engine.w143.seq.w2_movies = value.movies;
    engine.w143.seq.selected_strips = value.selected;
    engine.w163.selected_strips = value.selected_legacy;
    engine.w143.seq.selected_left_handles = value.left;
    engine.w143.seq.selected_right_handles = value.right;
}
fn equal(a: &Shot,b: &Shot) -> bool {
    a.selected==b.selected && a.selected_legacy==b.selected_legacy &&
        a.timeline==b.timeline && a.movies==b.movies && a.left==b.left && a.right==b.right && a.advanced_state==b.advanced_state
}
fn err(s: impl Into<String>) -> AetherError { AetherError::InvalidInput(s.into()) }
fn keys(p:&Value, allowed:&[&str]) -> Result<(),AetherError> {
    let o=p.as_object().ok_or_else(||err("params must be object"))?;
    if let Some(k)=o.keys().find(|k|!allowed.contains(&k.as_str())){return Err(err(format!("Unsupported editor parameter {k}")))}
    Ok(())
}
fn integer(v:&Value)->Result<i32,AetherError>{
    v.as_i64().and_then(|v| i32::try_from(v).ok()).ok_or_else(||err("Explicit slide offset must be integer [frames,channels]"))
}
fn selected(p:&Value, engine:&AetherEngine)->Result<BTreeSet<String>, AetherError> {
    if let Some(v)=p.get("strips") {
        return v.as_array().ok_or_else(||err("strips must list selected strip names"))?.iter()
            .map(|v|v.as_str().map(str::to_owned).ok_or_else(||err("Invalid strip name"))).collect()
    }
    let a=&engine.w143.seq.selected_strips;let b=&engine.w163.selected_strips;
    if !a.is_empty()&&!b.is_empty()&&a!=b{return Err(err("Conflicting historical selection stores: specify strips"))}
    Ok(if a.is_empty(){b.clone()}else{a.clone()})
}
fn history(engine:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    if engine.tx.is_active(){return Err(err("VSE editor history cannot mix with scene transaction"))}
    let wanted=if id=="ed.undo"{engine.w143.seq.w2_history.undo.last()}else{engine.w143.seq.w2_history.redo.last()}
        .cloned().ok_or_else(||err("VSE history empty"))?;
    let (expect,restore)=if id=="ed.undo"{(&wanted.after,wanted.before.clone())}else{(&wanted.before,wanted.after.clone())};
    if !equal(&shot(engine),expect){return Err(err("VSE history stale after unrelated edits"))}
    apply(engine,restore);
    let history=&mut engine.w143.seq.w2_history;
    if id=="ed.undo"{history.undo.pop();history.redo.push(wanted);}
    else{history.redo.pop();history.undo.push(wanted);}
    Ok(json!({"op":id,"editor":"SEQUENCER","restored":true,"selected":engine.w143.seq.selected_strips,"backend":"rust_native"}))
}
fn remember(engine:&mut AetherEngine,before:Shot,after:Shot){
    apply(engine,after.clone());
    let h=&mut engine.w143.seq.w2_history;
    h.redo.clear();h.undo.push(HistoryStep{before,after});
    if h.undo.len()>8{h.undo.remove(0);}
}
fn handle_operation(engine:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    let key=if id=="sequencer.select_handles"{"side"}else{"action"};
    keys(p,&[key])?;
    if id=="sequencer.select_handles" && engine.sequencer.strips.is_empty(){return Err(err("No headless implementation: sequencer.select_handles without timeline context"))}
    if engine.w143.seq.meta_open.is_some() || !engine.w143.seq.retiming_keys.is_empty() {
        return Err(err("Nested/retiming selection requires explicit context not represented here"))
    }
    let mode=match p.get(key){None=>if key=="side"{"BOTH"}else{"TOGGLE"},Some(v)=>v.as_str().ok_or_else(||err("Invalid selection enum"))?};
    let before=shot(engine);
    let initial=aether_sequencer::modal_w2::HandleSelection{
        strips:selected(p,engine)?,left:before.left.clone(),right:before.right.clone()
    };
    let computed=if key=="side"{aether_sequencer::modal_w2::select_handles(&engine.sequencer,&initial,mode)}
        else{aether_sequencer::modal_w2::select_all(&engine.sequencer,&initial,mode)}.map_err(err)?;
    let mut after=before.clone();
    after.selected=computed.strips.clone();after.selected_legacy=computed.strips;after.left=computed.left;after.right=computed.right;
    let changed=!equal(&before,&after);
    if changed{remember(engine,before,after);}
    Ok(json!({"op":id,"strip_count":engine.sequencer.strips.len(),"cuts":engine.sequencer.cut_frames(),
        "changed":changed,"selected":engine.w143.seq.selected_strips,"left":engine.w143.seq.selected_left_handles,
        "right":engine.w143.seq.selected_right_handles,"backend":"rust_native"}))
}
pub fn execute(engine:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(engine,id,p)}
    if !supports_operator(id){return Err(err(format!("Unsupported W2 VSE operation {id}")))}
    if matches!(id,"sequencer.movie_strip_add"|"sequencer.deinterlace_selected_movies"){
        return movie_operation(engine,id,p)
    }
    if matches!(id,"sequencer.select_handles"|"sequencer.select_all"){
        return handle_operation(engine,id,p)
    }
    // Blender macro's RNA exposes duplicate and seq_slide sub-operators.
    // The headless contract requires explicit value, rather than entering a mouse loop.
    keys(p,&["strips","TRANSFORM_OT_seq_slide","SEQUENCER_OT_duplicate"])?;
    let slide=p.get("TRANSFORM_OT_seq_slide").ok_or_else(||err(format!("No headless implementation: {id} without explicit TRANSFORM_OT_seq_slide.value")))?;
    keys(slide,&["value"])?;
    let value=slide.get("value").and_then(Value::as_array).filter(|v|v.len()==2).ok_or_else(||err("Missing explicit slide value [frames,channels]"))?;
    let frame=integer(&value[0])?;let channel=integer(&value[1])?;
    let linked=id=="sequencer.duplicate_move_linked";
    if let Some(duplicate)=p.get("SEQUENCER_OT_duplicate") {
        keys(duplicate,&["linked"])?;
        if let Some(v)=duplicate.get("linked") {
            if v.as_bool()!=Some(linked){return Err(err("Linked parameter conflicts with selected macro"))}
        }
    }
    let selected=selected(p,engine)?;
    let seq=&engine.w143.seq;
    if !seq.selected_left_handles.is_empty() || !seq.selected_right_handles.is_empty(){return Err(err("Strip-handle slide context not yet represented"))}
    if seq.meta_open.is_some(){return Err(err("Open meta editing requires nested strip context"))}
    // Avoid copying stale or incomplete side tables. Source strips with any such
    // metadata need their native modifiers, retiming or connection ownership.
    if selected.iter().any(|name|seq.strip_modifiers.contains_key(name)
        || seq.active_modifier.contains_key(name)||seq.color_tags.contains_key(name)
        || seq.proxies_enabled.contains(name)||seq.fades.contains_key(name)
        || seq.retiming_keys.contains_key(name)||seq.metas.contains_key(name)
        ||seq.connections.iter().any(|(a,b)|a==name||b==name)){
        return Err(err("Selected strip has advanced metadata requiring duplicate-data context"))
    }
    let preview=aether_sequencer::modal_w2::duplicate_move(&engine.sequencer,&selected,frame,channel).map_err(err)?;
    let before=shot(engine);
    let names:BTreeSet<_>=preview.copies.values().cloned().collect();
    let after=Shot {timeline:preview.timeline,movies:before.movies.clone(),selected:names.clone(),selected_legacy:names,left:BTreeSet::new(),right:BTreeSet::new(),advanced_state:before.advanced_state.clone()};
    remember(engine,before,after);
    Ok(json!({"op":id,"copies":preview.copies,"selected":engine.w143.seq.selected_strips,
        "frame_delta":frame,"channel_delta":channel,"linked":linked,
        "limitations":"Simple ColorStrip only, no overlap shuffle or external data links","backend":"rust_native"}))
}


fn movie_operation(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if e.tx.is_active(){return Err(err("VSE movie session editor history cannot mix with scene transaction"))}
    if e.w143.seq.meta_open.is_some()||!e.w143.seq.metas.is_empty()||!e.w143.seq.retiming_keys.is_empty(){return Err(err("Nested/retiming media context requires native decoder mapping"))}
    let before=shot(e);let mut after=before.clone();
    if id=="sequencer.movie_strip_add"{
        let loaded=ops_codex_w2_movie::add(&before.movies,&before.timeline,&e.repo_root,p)?;
        after.timeline=loaded.timeline;after.movies=loaded.registry;
        let name=loaded.name;
        after.selected=BTreeSet::from([name.clone()]);after.selected_legacy=after.selected.clone();after.left.clear();after.right.clear();
        let reply=ops_codex_w2_movie::info(&after.movies,&after.timeline,&after.selected)?;
        remember(e,before,after);
        return Ok(json!({"op":id,"status":"FINISHED","name":name,"media":reply,
            "backend":"rust_native","limits":"Explicit bounded raw silent AVI subset; no interactive movie import macro claim"}))
    }
    keys(p,&[])?;
    if e.sequencer.strips.is_empty(){return Err(err("No headless implementation: deinterlace without explicit VSE timeline"))}
    let names=selected(p,e)?;
    let (registry,count)=ops_codex_w2_movie::deinterlace(&before.movies,&before.timeline,&names)?;
    after.movies=registry;
    let changed=!equal(&before,&after);
    if changed{remember(e,before,after);}
    Ok(json!({"op":id,"status":"FINISHED","changed":changed,"changed_movies":count,"backend":"rust_native"}))
}
pub fn movie_tool(e:&AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if e.w143.seq.meta_open.is_some(){return Err(err("Nested movie context unsupported"))}
    if id=="sequencer.movie_info"{
        keys(p,&[])?;let names=selected(p,e)?;
        let mut info=ops_codex_w2_movie::info(&e.w143.seq.w2_movies,&e.sequencer,&names)?;
        info["undo_depth"]=json!(e.w143.seq.w2_history.undo.len());info["redo_depth"]=json!(e.w143.seq.w2_history.redo.len());
        return Ok(info);
    }
    if id=="sequencer.movie_frame"{
        let name=p.get("strip").and_then(Value::as_str).ok_or_else(||err("Explicit movie strip required"))?;
        if e.w143.seq.retiming_keys.contains_key(name){return Err(err("Retimed source mapping unsupported"))}
        return ops_codex_w2_movie::frame(&e.w143.seq.w2_movies,&e.sequencer,p);
    }
    Err(err("Unknown native movie tool"))
}

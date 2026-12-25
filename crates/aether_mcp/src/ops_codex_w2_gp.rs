//! Explicit native GP drawing context and full-stroke duplication.
//! This operates on the existing Wave143 drawing store, not arbitrary Blender
//! Grease Pencil datablocks or an invented mouse/projection context.
use crate::AetherEngine;
use crate::ops_wave143_gp::{GpMaterialSlot,GpObjectState};
use aether_core::AetherError;
use aether_modifiers::{GpDrawing,GpStroke};
use serde_json::{json,Value};
use std::collections::BTreeSet;

const MAX_POINTS:usize=100_000;
pub const OPERATORS:&[&str]=&["grease_pencil.duplicate_move","grease_pencil.duplicate"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("GREASE_PENCIL")
}
#[derive(Debug,Clone)]
struct Step{before:GpObjectState,after:GpObjectState}
#[derive(Debug,Clone,Default)]
pub struct GpHistory{undo:Vec<Step>,redo:Vec<Step>}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected explicit grease pencil object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported GP parameter {k}")))}
    }Ok(())
}
fn frame(v:&Value)->Result<i32,AetherError>{
    v.as_i64().and_then(|v|i32::try_from(v).ok()).filter(|v|(-1_048_574..=1_048_574).contains(v)).ok_or_else(||err("Explicit valid integer frame required"))
}
fn name(value:&Value)->Result<&str,AetherError>{
    value.as_str().filter(|v|!v.is_empty()&&v.len()<=63&&!v.contains('\0')).ok_or_else(||err("Explicit valid GP name required"))
}
fn validate_stroke(s:&GpStroke,nm:usize)->Result<usize,AetherError>{
    let n=s.points.len();
    if n==0||n>MAX_POINTS||s.material_index as usize>=nm
        ||[s.radii.len(),s.opacities.len(),s.colors.len(),s.uvs.len(),s.weights.len()].iter().any(|&v|v!=n){
        return Err(err("Malformed GP stroke attributes or material index"))
    }
    if s.points.iter().flatten().any(|v|!v.is_finite()||v.abs()>1.0e6)
        ||s.radii.iter().any(|v|!v.is_finite()||*v<0.0||*v>1000.0)
        ||s.opacities.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v))
        ||s.colors.iter().flatten().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v))
        ||s.weights.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v))
        ||s.uvs.iter().any(|v|!v.is_finite()||v.abs()>1.0e6){
        return Err(err("GP attributes out of finite bounded domain"))
    }
    Ok(n)
}
fn validate(d:&GpDrawing,nm:usize)->Result<usize,AetherError>{
    let mut total=0usize;
    for s in &d.strokes{
        total=total.checked_add(validate_stroke(s,nm)?).ok_or_else(||err("GP point budget overflow"))?;
        if total>MAX_POINTS{return Err(err("GP point budget exceeded"))}
    }
    Ok(total)
}
fn equal(a:&GpObjectState,b:&GpObjectState)->Result<bool,AetherError>{
    Ok(serde_json::to_value(a).map_err(|e|err(e.to_string()))?==serde_json::to_value(b).map_err(|e|err(e.to_string()))?)
}
fn remember(e:&mut AetherEngine,before:GpObjectState,after:GpObjectState)->Result<bool,AetherError>{
    if equal(&before,&after)?{return Ok(false)}
    e.w143.gp=after.clone();let h=&mut e.w143.w2_gp_history;h.redo.clear();
    h.undo.push(Step{before,after});if h.undo.len()>4{h.undo.remove(0);}
    Ok(true)
}
fn single_layer(g:&GpObjectState)->Result<usize,AetherError>{
    if g.layers.len()!=1||g.active_layer!=0||!g.layer_groups.is_empty()||g.layers[0].hidden||g.layers[0].locked
        ||g.layers[0].group.is_some()||!g.layers[0].masks.is_empty(){
        return Err(err("Only one explicit visible unlocked POLY drawing layer supported"))
    }
    Ok(0)
}
fn strict_selection(v:&Value,n:usize)->Result<BTreeSet<usize>,AetherError>{
    let a=v.as_array().ok_or_else(||err("Selected whole strokes need explicit indices"))?;
    let out:BTreeSet<_>=a.iter().map(|x|x.as_u64().and_then(|x|usize::try_from(x).ok()).filter(|&x|x<n)
        .ok_or_else(||err("Selected stroke out of bounds"))).collect::<Result<_,_>>()?;
    if out.len()!=a.len(){return Err(err("Duplicate selected stroke index"))}
    Ok(out)
}
pub fn tool(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if id=="gp.drawing_inspect"{
        keys(p,&["frame"])?;
        let f=frame(&p["frame"])?;let g=&e.w143.gp;let i=single_layer(g)?;
        let d=g.layers[i].frames.get(&f).ok_or_else(||err("No exact GP drawing frame"))?;
        validate(d,g.materials.len())?;
        let h=&e.w143.w2_gp_history;
        return Ok(json!({"frame":f,"layer":g.layers[i].name,"drawing":d,"selected":g.selected_strokes,"mode":g.mode,
            "selection_mode":g.selection_mode,"materials":g.materials,"undo_depth":h.undo.len(),"redo_depth":h.redo.len(),"backend":"rust_native"}))
    }
    if id!="gp.drawing_set"{return Err(err("Unsupported GP tool"))}
    keys(p,&["drawing","frame","layer","materials","selected","replace"])?;
    if e.tx.is_active(){return Err(err("GP session history cannot mix with scene transaction"))}
    let f=frame(&p["frame"])?;let layer=name(&p["layer"])?;
    let data=&p["drawing"];keys(data,&["frame","strokes"])?;
    let raw=data["strokes"].as_array().filter(|v|v.len()<=MAX_POINTS).ok_or_else(||err("Invalid GP stroke list"))?;
    for s in raw{keys(s,&["points","radii","opacities","colors","uvs","weights","cyclic","material_index"])?;}
    let d:GpDrawing=serde_json::from_value(data.clone()).map_err(|x|err(format!("Invalid native GP drawing: {x}")))?;
    if d.frame!=f{return Err(err("Drawing/frame mismatch"))}
    let ma=p["materials"].as_array().filter(|v|!v.is_empty()&&v.len()<=32).ok_or_else(||err("Explicit material slot names required"))?;
    let mut names=BTreeSet::new();let mut materials=Vec::new();
    for x in ma{let n=name(x)?;if !names.insert(n){return Err(err("Ambiguous material name"))}
        materials.push(GpMaterialSlot{name:n.into(),hidden:false,locked:false,selected:false});}
    validate(&d,materials.len())?;
    let sel=strict_selection(&p["selected"],d.strokes.len())?;
    let existing=&e.w143.gp;let i=single_layer(existing)?;
    if existing.materials.iter().any(|m|m.hidden||m.locked){return Err(err("Cannot replace locked or hidden material context"))}
    if p.get("replace").is_some_and(|v|!v.is_boolean()){return Err(err("replace must be boolean"))}
    if existing.layers[i].frames.len()>64{return Err(err("GP history frame budget exceeded"))}
    let mut existing_points=0usize;
    for d in existing.layers[i].frames.values(){existing_points+=validate(d,existing.materials.len())?;}
    if existing_points>MAX_POINTS{return Err(err("GP history point budget exceeded"))}
    if existing.stroke_clipboard.len()>MAX_POINTS{return Err(err("GP history clipboard budget exceeded"))}
    let mut clipboard_points=0usize;
    for s in &existing.stroke_clipboard{clipboard_points+=validate_stroke(s,existing.materials.len())?;if clipboard_points>MAX_POINTS{return Err(err("GP history clipboard point budget exceeded"))}}
    let before=existing.clone();
    if before.layers[i].frames.values().any(|f|!f.strokes.is_empty())&&before.layers[i].name!=layer{
        return Err(err("Cannot rename populated drawing layer through drawing_set"))
    }
    if before.layers[i].frames.iter().any(|(&k,d)|k!=f&&!d.strokes.is_empty()){
        return Err(err("Multiple populated frame contexts require native GP multi-frame support"))
    }
    if before.layers[i].frames.get(&f).is_some_and(|d|!d.strokes.is_empty())&&p.get("replace").and_then(Value::as_bool)!=Some(true){
        return Err(err("Explicit replace:true required for an existing populated GP drawing"))
    }
    let mut after=before.clone();after.layers[i].name=layer.into();after.layers[i].frames.insert(f,d);
    after.mode="EDIT".into();after.selection_mode="STROKE".into();after.curve_type="POLY".into();
    after.materials=materials;after.active_material=0;after.selected_strokes=sel;
    let changed=remember(e,before,after)?;
    Ok(json!({"frame":f,"layer":layer,"changed":changed,"selected":e.w143.gp.selected_strokes,
        "backend":"rust_native","limits":"Native one-layer drawing, whole POLY strokes, identity transform"}))
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    if e.tx.is_active(){return Err(err("GP session history cannot mix with scene transaction"))}
    let h=&e.w143.w2_gp_history;let undo=id=="ed.undo";
    let step=if undo{h.undo.last()}else{h.redo.last()}.cloned().ok_or_else(||err("GP history empty"))?;
    let (expect,restore)=if undo{(&step.after,step.before.clone())}else{(&step.before,step.after.clone())};
    if !equal(&e.w143.gp,expect)?{return Err(err("GP history stale after unrelated edits"))}
    e.w143.gp=restore;let h=&mut e.w143.w2_gp_history;
    if undo{h.undo.pop();h.redo.push(step);}else{h.redo.pop();h.undo.push(step);}
    Ok(json!({"op":id,"editor":"GREASE_PENCIL","restored":true,"backend":"rust_native"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported GP operator"))}
    if e.tx.is_active(){return Err(err("GP session history cannot mix with scene transaction"))}
    let moved=id=="grease_pencil.duplicate_move";
    if moved{keys(p,&["frame","GREASE_PENCIL_OT_duplicate","TRANSFORM_OT_translate"])?}
    else{keys(p,&["frame"])?}
    let f=p.get("frame").ok_or_else(||err("No headless implementation: explicit GP drawing frame/context required")).and_then(frame)?;
    let delta=if moved{
        if let Some(d)=p.get("GREASE_PENCIL_OT_duplicate"){keys(d,&[])?;}
        let tr=p.get("TRANSFORM_OT_translate").ok_or_else(||err("Explicit GP translate.value required"))?;
        keys(tr,&["value"])?;
        let a=tr["value"].as_array().filter(|v|v.len()==3).ok_or_else(||err("Translate vector requires 3 components"))?;
        let mut d=[0.;3];for j in 0..3{d[j]=a[j].as_f64().filter(|v|v.is_finite()&&v.abs()<=1.0e6).ok_or_else(||err("Invalid GP translation"))?;}d
    }else{[0.;3]};
    let existing=&e.w143.gp;let i=single_layer(existing)?;
    if existing.layers[i].frames.len()>64||existing.layers[i].frames.iter().any(|(&k,d)|k!=f&&!d.strokes.is_empty()){
        return Err(err("Multiple GP frame contexts unsupported"))
    }
    let before=existing.clone();
    if before.mode!="EDIT"||before.selection_mode!="STROKE"||before.curve_type!="POLY"{
        return Err(err("No headless implementation: explicit EDIT/STROKE/POLY context required"))
    }
    if before.materials.is_empty()||before.materials.iter().any(|m|m.hidden||m.locked){
        return Err(err("Hidden/locked or absent material context not represented"))
    }
    let d=before.layers[i].frames.get(&f).ok_or_else(||err("GP frame context absent"))?;
    let total=validate(d,before.materials.len())?;
    if before.selected_strokes.iter().any(|&x|x>=d.strokes.len()){return Err(err("Stale stroke selection"))}
    let mut copies=Vec::new();let mut copy_points=0usize;
    for &j in &before.selected_strokes{
        let mut s=d.strokes[j].clone();
        for p in &mut s.points{for k in 0..3{p[k]+=delta[k];}}
        copy_points+=validate_stroke(&s,before.materials.len())?;
        if total+copy_points>MAX_POINTS{return Err(err("GP duplication would exceed point budget"))}
        copies.push(s);
    }
    let n=copies.len();let mut after=before.clone();let dst=after.layers[i].frames.get_mut(&f).unwrap();
    let begin=dst.strokes.len();dst.strokes.extend(copies);
    after.selected_strokes=(begin..begin+n).collect();
    let changed=remember(e,before,after)?;
    Ok(json!({"op":id,"frame":f,"duplicated":n,"changed":changed,"selected":e.w143.gp.selected_strokes,
        "status":"FINISHED","backend":"rust_native","limits":"Explicit whole POLY strokes; no arbitrary UI transform"}))
}


//! Explicit typed slotted-action registry on the real scene/armature identities.
//! A5's SlottedAction is the only storage for these action channelbags. Legacy
//! flat Action names must not overlap. Native session scope, no .blend claim.
use crate::AetherEngine;
use aether_animation::{FCurve,Keyframe};
use aether_animation::codex_w2_slots::{SlottedAction,SlotHandle,TargetKind};
use aether_core::{AetherError,ObjectId};
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};

pub const OPERATORS:&[&str]=&["anim.version_bone_hide_property"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
pub fn explicit_history(id:&str,p:&Value)->bool{
    matches!(id,"ed.undo"|"ed.redo")&&p.get("editor").and_then(Value::as_str)==Some("SLOTTED_ACTION")
}
#[derive(Debug,Clone)]
struct Assignment{action:String,slot:SlotHandle}
#[derive(Debug,Clone)]
struct Binding{armature:String,data_action:Assignment,object_action:Assignment}
#[derive(Debug,Clone,Default)]
struct Store{actions:BTreeMap<String,SlottedAction>,bindings:BTreeMap<ObjectId,Binding>}
#[derive(Debug,Clone)]
struct Step{before:Store,after:Store}
#[derive(Debug,Clone,Default)]
pub struct SlotSession{store:Store,undo:Vec<Step>,redo:Vec<Step>}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected slotted-action object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported slotted-action field {k}")))}
    }Ok(())
}
fn text(p:&Value,max:usize)->Result<&str,AetherError>{
    p.as_str().filter(|v|!v.is_empty()&&v.len()<=max&&!v.contains('\0')).ok_or_else(||err("Missing or invalid bounded string"))
}
fn array<'a>(p:&'a Value,max:usize,label:&str)->Result<&'a Vec<Value>,AetherError>{
    p.as_array().filter(|a|a.len()<=max).ok_or_else(||err(format!("Invalid or oversized {label}")))
}
fn handle(p:&Value)->Result<SlotHandle,AetherError>{
    p.as_u64().and_then(|v|u32::try_from(v).ok()).filter(|v|*v!=0).map(SlotHandle).ok_or_else(||err("Nonzero u32 slot handle required"))
}
fn kind(p:&Value)->Result<TargetKind,AetherError>{
    match p.as_str(){Some("OBJECT")=>Ok(TargetKind::Object),Some("ARMATURE")=>Ok(TargetKind::Armature),_=>Err(err("Only explicit OBJECT/ARMATURE target kinds supported"))}
}
fn kind_name(k:TargetKind)->Result<&'static str,AetherError>{
    match k{TargetKind::Object=>Ok("OBJECT"),TargetKind::Armature=>Ok("ARMATURE"),_=>Err(err("Unexpected slotted registry target type"))}
}
fn assignment(p:&Value)->Result<Assignment,AetherError>{
    keys(p,&["action","slot"])?;
    Ok(Assignment{action:text(&p["action"],63)?.into(),slot:handle(&p["slot"])?})
}
fn keyframe(p:&Value)->Result<Keyframe,AetherError>{
    keys(p,&["frame","value","interpolation","handle_left","handle_right"])?;
    let k:Keyframe=serde_json::from_value(p.clone()).map_err(|e|err(format!("Invalid keyframe: {e}")))?;
    if [k.frame,k.value,k.handle_left[0],k.handle_left[1],k.handle_right[0],k.handle_right[1]].iter().any(|v|!v.is_finite()||v.abs()>1e8){
        return Err(err("Keyframe outside finite bounded domain"))
    }
    Ok(k)
}
fn load_store(e:&AetherEngine,p:&Value)->Result<Store,AetherError>{
    keys(p,&["actions","bindings","replace"])?;
    if p.get("replace").is_some_and(|v|!v.is_boolean()){return Err(err("replace must be boolean"))}
    let mut store=Store::default();let mut nk=0usize;
    for a in array(&p["actions"],32,"actions")?{
        keys(a,&["name","layer_name","keyframe_strip","slots"])?;
        let name=text(&a["name"],63)?;
        if e.actions.contains_key(name)||store.actions.contains_key(name){
            return Err(err("Action name conflicts with another native or legacy action"))
        }
        let mut action=SlottedAction::new(name);
        if !a["layer_name"].is_null(){action.create_layer(text(&a["layer_name"],63)?).map_err(err)?;}
        let strip=a["keyframe_strip"].as_bool().ok_or_else(||err("keyframe_strip must be boolean"))?;
        if strip{action.create_keyframe_strip().map_err(err)?;}
        for s in array(&a["slots"],64,"slots")?{
            keys(s,&["handle","kind","name","curves"])?;
            let h=handle(&s["handle"])?;let k=kind(&s["kind"])?;let n=text(&s["name"],63)?;
            action.insert_slot(h,k,n).map_err(err)?;
            let mut seen=BTreeSet::new();
            for c in array(&s["curves"],128,"curves")?{
                keys(c,&["data_path","array_index","keyframes"])?;
                let path=text(&c["data_path"],512)?;
                let ix=c["array_index"].as_u64().filter(|v|*v<=1024).ok_or_else(||err("Invalid curve array index"))? as usize;
                if !seen.insert((path,ix)){return Err(err("Duplicate curve path/index"))}
                let kk=array(&c["keyframes"],4096,"keyframes")?;
                if kk.is_empty(){return Err(err("Empty authored curve not representable by native keyframe-only slot loader"))}
                let mut last=None;
                for k in kk{
                    let val=keyframe(k)?;
                    if last.is_some_and(|v:f64|val.frame-v<1e-9){return Err(err("Curve keys must be strictly ordered and distinct in native key tolerance"))}
                    last=Some(val.frame);nk+=1;if nk>4096{return Err(err("Slotted registry keyframe budget exceeded"))}
                    action.keyframe(h,path,ix,val).map_err(err)?;
                }
            }
        }
        store.actions.insert(name.into(),action);
    }
    for b in array(&p["bindings"],128,"bindings")?{
        keys(b,&["object_id","armature","data_action","object_action"])?;
        let id=ObjectId(b["object_id"].as_u64().ok_or_else(||err("Explicit stable object ID required"))?);
        let b=Binding{armature:text(&b["armature"],63)?.into(),data_action:assignment(&b["data_action"])?,
            object_action:assignment(&b["object_action"])?};
        if store.bindings.insert(id,b).is_some(){return Err(err("Duplicate armature binding"))}
    }
    validate_store(e,&store)?;
    Ok(store)
}
fn action_slot<'a>(s:&'a Store,a:&Assignment,k:TargetKind)->Result<&'a SlottedAction,AetherError>{
    let action=s.actions.get(&a.action).ok_or_else(||err("Assigned action does not exist"))?;
    action.channelbag(a.slot,k).map_err(err)?;Ok(action)
}
fn validate_store(e:&AetherEngine,s:&Store)->Result<(),AetherError>{
    if s.actions.keys().any(|n|e.actions.contains_key(n)){return Err(err("Legacy action now conflicts with typed slotted registry"))}
    let mut keys_count=0usize;
    for a in s.actions.values(){
        for sl in a.slots(){
            if let Some(b)=a.channelbag(sl.handle,sl.kind).map_err(err)?{
                for c in &b.fcurves{keys_count+=c.keyframes.len();if keys_count>4096{return Err(err("Slotted registry keyframe budget exceeded"))}}
            }
        }
    }
    for (&id,b) in &s.bindings{
        let ob=e.scene.objects.get(&id).ok_or_else(||err("Bound scene object no longer exists"))?;
        if ob.object_type!="ARMATURE" || ob.name!=b.armature || !e.armatures.contains_key(&b.armature) ||
            e.scene.objects.values().filter(|o|o.name==ob.name).count()!=1{
            return Err(err("Bound ARMATURE object and its unique native armature data must match explicitly"))
        }
        action_slot(s,&b.data_action,TargetKind::Armature)?;
        action_slot(s,&b.object_action,TargetKind::Object)?;
    }
    Ok(())
}
fn view(s:&Store)->Result<Value,AetherError>{
    let mut actions=Vec::new();
    for a in s.actions.values(){
        let mut slots=Vec::new();
        for row in a.slots(){
            let bag=a.channelbag(row.handle,row.kind).map_err(err)?;
            slots.push(json!({"handle":row.handle.0,"kind":kind_name(row.kind)?,"name":row.display_name,"identifier":row.identifier,
                "curves":bag.map(|v|v.fcurves.clone()).unwrap_or_default(),"has_channelbag":bag.is_some()}));
        }
        actions.push(json!({"name":a.name,"layer_name":a.layer_name(),"keyframe_strip":a.has_keyframe_strip(),"slots":slots}));
    }
    let bindings:Vec<_>=s.bindings.iter().map(|(id,b)|json!({"object_id":id.0,"armature":b.armature,
        "data_action":{"action":b.data_action.action,"slot":b.data_action.slot.0},
        "object_action":{"action":b.object_action.action,"slot":b.object_action.slot.0}})).collect();
    Ok(json!({"actions":actions,"bindings":bindings}))
}
fn remember(e:&mut AetherEngine,before:Store,after:Store)->Result<bool,AetherError>{
    if view(&before)?==view(&after)?{return Ok(false)}
    let s=&mut e.w140.w2_slots;
    s.store=after.clone();s.redo.clear();s.undo.push(Step{before,after});
    if s.undo.len()>4{s.undo.remove(0);}
    Ok(true)
}
pub fn tool(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if id=="animation.slotted_inspect"{
        keys(p,&[])?;let s=&e.w140.w2_slots;validate_store(e,&s.store)?;
        return Ok(json!({"store":view(&s.store)?,"undo_depth":s.undo.len(),"redo_depth":s.redo.len(),"backend":"rust_native"}))
    }
    if id!="animation.slotted_configure"{return Err(err("Unknown slotted-action tool"))}
    if e.tx.is_active(){return Err(err("Slotted action history cannot mix with scene transaction"))}
    let before=e.w140.w2_slots.store.clone();validate_store(e,&before)?;
    if (!before.actions.is_empty()||!before.bindings.is_empty())&&p.get("replace").and_then(Value::as_bool)!=Some(true){
        return Err(err("Explicit replace:true required for populated slotted registry"))
    }
    let after=load_store(e,p)?;
    let changed=remember(e,before,after)?;
    Ok(json!({"store":view(&e.w140.w2_slots.store)?,"changed":changed,"backend":"rust_native",
        "limits":"Native session slotted registry, no legacy flat-action duplication or automatic playback/.blend import"}))
}
fn history(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    keys(p,&["editor"])?;
    if e.tx.is_active(){return Err(err("Slotted action history cannot mix with scene transaction"))}
    let s=&e.w140.w2_slots;let undo=id=="ed.undo";
    let step=if undo{s.undo.last()}else{s.redo.last()}.cloned().ok_or_else(||err("Slotted action history empty"))?;
    let (expect,restore)=if undo{(&step.after,step.before.clone())}else{(&step.before,step.after.clone())};
    validate_store(e,&s.store)?;validate_store(e,&restore)?;
    if view(&s.store)?!=view(expect)?{return Err(err("Slotted action history stale"))}
    let s=&mut e.w140.w2_slots;s.store=restore;
    if undo{s.undo.pop();s.redo.push(step);}else{s.redo.pop();s.undo.push(step);}
    Ok(json!({"op":id,"editor":"SLOTTED_ACTION","restored":true,"backend":"rust_native"}))
}
fn bone_hide_path(c:&FCurve,bones:&[aether_rigging::Bone])->Result<Option<String>,AetherError>{
    let Some(inner)=c.data_path.strip_prefix("bones[").and_then(|s|s.strip_suffix("].hide")) else{return Ok(None)};
    let name:String=serde_json::from_str(inner).map_err(|_|err("Invalid armature hide path"))?;
    if c.array_index!=0||bones.iter().filter(|b|b.name==name).count()!=1{
        return Err(err("Hide curve must address an actual unique scalar bone"))
    }
    Ok(Some(format!("pose.{}",c.data_path)))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if explicit_history(id,p){return history(e,id,p)}
    if !supports_operator(id){return Err(err("Unsupported slotted operator"))}
    keys(p,&[])?;
    if e.tx.is_active(){return Err(err("Slotted action history cannot mix with scene transaction"))}
    let selected=&e.w152.selected_objects;
    if selected.is_empty()||selected!=&e.w149.outliner.selected_objects{
        return Err(err("No headless implementation: active synchronized object selection and typed slot assignments required"))
    }
    let before=e.w140.w2_slots.store.clone();validate_store(e,&before)?;
    let mut after=before.clone();let mut modified=0usize;let mut copied=0usize;
    for name in selected{
        let mut rows=e.scene.objects.values().filter(|o|&o.name==name);
        let o=rows.next().ok_or_else(||err("Stale selected object"))?;
        if rows.next().is_some(){return Err(err("Ambiguous selected object"))}
        if o.object_type!="ARMATURE"{continue}
        let Some(binding)=before.bindings.get(&o.id) else{continue};
        let source=action_slot(&before,&binding.data_action,TargetKind::Armature)?;
        let Some(bag)=source.channelbag(binding.data_action.slot,TargetKind::Armature).map_err(err)? else{continue};
        let rig=e.armatures.get(&binding.armature).ok_or_else(||err("Armature missing"))?;
        let mut had_curve=false;
        for c in &bag.fcurves{
            let Some(destpath)=bone_hide_path(c,&rig.bones)? else{continue};
            had_curve=true;
            let dest=after.actions.get_mut(&binding.object_action.action).ok_or_else(||err("Destination action unavailable"))?;
            if dest.copy_curve_from(source,binding.data_action.slot,TargetKind::Armature,&c.data_path,c.array_index,
                binding.object_action.slot,TargetKind::Object,&destpath).map_err(err)?{copied+=1;}
        }
        if had_curve{modified+=1;}
    }
    if modified==0{return Err(err("CANCELLED: no selected armature hide curves with assigned data/object slots"))}
    validate_store(e,&after)?;
    let changed=remember(e,before,after)?;
    Ok(json!({"op":id,"status":"FINISHED","modified_armatures":modified,"copied_curves":copied,"changed":changed,
        "backend":"rust_native","limits":"First layer/keyframe strip typed native slots; only represented scalar FCurve keys/handles/interpolation"}))
}


pub fn configure_schema()->Value{
    let vec2=json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2});
    let key=json!({"type":"object","required":["frame","value","interpolation","handle_left","handle_right"],
        "properties":{"frame":{"type":"number"},"value":{"type":"number"},
        "interpolation":{"enum":["CONSTANT","LINEAR","BEZIER"]},"handle_left":vec2,"handle_right":vec2}});
    let curve=json!({"type":"object","required":["data_path","array_index","keyframes"],
        "properties":{"data_path":{"type":"string"},"array_index":{"type":"integer"},"keyframes":{"type":"array","items":key}}});
    let slot=json!({"type":"object","required":["handle","kind","name","curves"],
        "properties":{"handle":{"type":"integer"},"kind":{"enum":["OBJECT","ARMATURE"]},"name":{"type":"string"},"curves":{"type":"array","items":curve}}});
    let action=json!({"type":"object","required":["name","layer_name","keyframe_strip","slots"],
        "properties":{"name":{"type":"string"},"layer_name":{"type":["string","null"]},"keyframe_strip":{"type":"boolean"},"slots":{"type":"array","items":slot}}});
    let assignment=json!({"type":"object","required":["action","slot"],"properties":{"action":{"type":"string"},"slot":{"type":"integer"}}});
    let bind=json!({"type":"object","required":["object_id","armature","data_action","object_action"],
        "properties":{"object_id":{"type":"integer"},"armature":{"type":"string"},"data_action":assignment,"object_action":assignment}});
    json!({"type":"object","required":["actions","bindings"],"properties":{"actions":{"type":"array","items":action},
        "bindings":{"type":"array","items":bind},"replace":{"type":"boolean"}}})
}

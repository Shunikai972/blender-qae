//! Canonical persistent Object COPY_LOCATION stack from A2.
//! No one-shot alias, no independent MCP side table. Exact explicit owner
//! context and native Scene transactions.
use crate::AetherEngine;
use aether_core::{AetherError,ObjectId,ConstraintId};
use aether_scene::{Scene,object_constraints::ObjectConstraintKind};
use serde_json::{json,Value};

pub fn supports_operator(id:&str)->bool{
    matches!(id,"object.constraint_add"|"object.constraint_add_with_targets"|
        "constraint.copy"|"constraint.delete"|"constraint.move_to_index"|"constraint.move_up"|"constraint.move_down")
}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected constraint argument object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported persistent constraint parameter {k}")))}
    }Ok(())
}
fn name_id(scene:&Scene,v:&Value)->Result<ObjectId,AetherError>{
    let n=v.as_str().ok_or_else(||err("Explicit object name required"))?;
    let mut found=scene.objects.values().filter(|o|o.name==n);
    let id=found.next().ok_or_else(||err("Object not found"))?.id;
    if found.next().is_some(){return Err(err("Ambiguous object name"))}Ok(id)
}
fn owner(e:&AetherEngine,p:&Value,editing:bool)->Result<ObjectId,AetherError>{
    let id=name_id(&e.scene,&p["object"])?;
    if editing{
        let mode=e.w142.object_mode.as_str();
        if (!mode.is_empty()&&mode!="OBJECT")||e.w142.pose_mode{return Err(err("Persistent object constraint operations require explicit OBJECT context"))}
    }Ok(id)
}
fn c_id(scene:&Scene,owner:ObjectId,p:&Value)->Result<ConstraintId,AetherError>{
    let rows=scene.constraints_for(owner)?;
    match(p.get("constraint"),p.get("constraint_id")){
        (Some(n),None)=>{
            let n=n.as_str().ok_or_else(||err("Constraint name must be string"))?;
            let mut found=rows.iter().filter(|r|r.name==n);
            let id=found.next().ok_or_else(||err("Constraint absent"))?.id;
            if found.next().is_some(){return Err(err("Ambiguous constraint name"))}Ok(id)
        }
        (None,Some(v))=>{
            let s=v.as_str().ok_or_else(||err("Constraint ID must be canonical decimal string"))?;
            let id=s.parse::<u64>().ok().filter(|n|*n!=0&&n.to_string()==s).map(ConstraintId).ok_or_else(||err("Invalid stable ConstraintId"))?;
            if !rows.iter().any(|r|r.id==id){return Err(err("Constraint does not belong to owner"))}Ok(id)
        }
        _=>Err(err("Specify exactly one constraint name or stable constraint_id"))
    }
}
fn state(scene:&Scene,owner:ObjectId)->Result<Value,AetherError>{
    let rows=scene.constraints_for(owner)?;
    let stack:Vec<_>=rows.iter().map(|r|{
        match &r.kind{
            ObjectConstraintKind::CopyLocation(c)=>{
                let target=c.target.and_then(|id|scene.objects.get(&id));
                json!({"id":r.id.0.to_string(),"name":r.name,"type":"COPY_LOCATION","target":target.map(|o|&o.name),
                    "target_id":c.target.map(|id|id.0.to_string()),"influence":r.influence,"mute":r.mute,
                    "axes":c.axes,"invert":c.invert,"use_offset":c.use_offset})
            }
        }
    }).collect();
    let o=&scene.objects[&owner];let evaluated=scene.evaluated_object_world_matrix(owner)?;
    Ok(json!({"object":o.name,"object_id":owner.0.to_string(),"stack":stack,
        "raw_location":o.transform.location,"raw_transform":o.transform,"evaluated_matrix":evaluated.m,
        "backend":"rust_native","limits":"Canonical persistent scene COPY_LOCATION WORLD stack and dependency evaluation; no other types/property-editor/pseudo context"}))
}
fn commit(e:&mut AetherEngine,stage:Scene,changed:bool,label:&str)->Result<(),AetherError>{
    if !changed{return Ok(())}
    if !e.tx.is_active(){e.tx.begin(label,&e.scene)?;e.tx.commit(&stage)?;}
    e.scene=stage;Ok(())
}
fn selected_target(e:&AetherEngine,owner:ObjectId)->Result<ObjectId,AetherError>{
    let o=&e.scene.objects[&owner];let sel=&e.w152.selected_objects;
    if !sel.contains(&o.name)||sel.len()!=2{return Err(err("Exactly active owner plus one actual selected target required"))}
    let s=sel.iter().find(|n|*n!=&o.name).unwrap();let target=name_id(&e.scene,&json!(s))?;
    for id in [owner,target]{
        let r=&e.scene.objects[&id];
        if e.w142.hidden_objects.contains(&r.name)||e.w149.outliner.hidden_collections.contains(&r.collection)||
            e.w149.outliner.disabled_collections.contains(&r.collection)||e.w149.outliner.excluded_collections.contains(&r.collection){
            return Err(err("Hidden/excluded selection cannot bind persistent constraint"))
        }
    }Ok(target)
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    let owner=owner(e,p,true)?;
    let mut stage=e.scene.clone();let mut changed=true;let mut status="FINISHED";let affected;
    if matches!(id,"object.constraint_add"|"object.constraint_add_with_targets"){
        keys(p,&["object","type"])?;
        if p.get("type").and_then(Value::as_str)!=Some("COPY_LOCATION"){return Err(err("Only canonical persistent COPY_LOCATION type supported"))}
        let cid=if id=="object.constraint_add"{stage.add_copy_location_constraint(owner)?}
            else{stage.add_copy_location_constraint_with_target(owner,Some(selected_target(e,owner)?))?};
        affected=Some(cid);
    }else{
        let mut allowed=vec!["object","constraint","constraint_id","owner"];
        if id=="constraint.move_to_index"{allowed.push("index")}
        if matches!(id,"constraint.copy"|"constraint.delete"){allowed.push("report")}
        keys(p,&allowed)?;
        if p.get("owner").is_some_and(|v|v.as_str()!=Some("OBJECT")){return Err(err("Only OBJECT owner context available"))}
        if p.get("report").is_some_and(|v|!v.is_boolean()){return Err(err("report must be Boolean"))}
        let cid=c_id(&stage,owner,p)?;
        let rows=stage.constraints_for(owner)?;
        let ix=rows.iter().position(|v|v.id==cid).ok_or_else(||err("Constraint index missing"))?;
        let len=rows.len();
        match id{
            "constraint.copy"=>{affected=Some(stage.duplicate_object_constraint(owner,cid)?);}
            "constraint.delete"=>{affected=Some(cid);stage.remove_object_constraint(owner,cid)?;}
            "constraint.move_to_index"=>{
                affected=Some(cid);let index=match p.get("index"){None=>0,Some(v)=>v.as_i64().ok_or_else(||err("index must be signed integer"))?.max(0)};
                if usize::try_from(index).ok().is_none_or(|v|v>=len){changed=false;}
                else{changed=stage.move_object_constraint(owner,cid,index as usize)?;}
            }
            "constraint.move_up"=>{
                affected=Some(cid);if ix==0{changed=false;status="CANCELLED"}else{changed=stage.move_object_constraint(owner,cid,ix-1)?;}
            }
            "constraint.move_down"=>{
                affected=Some(cid);if ix+1>=len{changed=false;status="CANCELLED"}else{changed=stage.move_object_constraint(owner,cid,ix+1)?;}
            }
            _=>return Err(err("Unsupported persistent constraint operator"))
        }
    }
    let fresh=if changed{state(&stage,owner)?}else{state(&e.scene,owner)?};
    commit(e,stage,changed,id)?;
    Ok(json!({"op":id,"status":status,"changed":changed,"affected_id":affected.map(|id|id.0.to_string()),"state":fresh,"backend":"rust_native"}))
}
fn boolp(p:&Value,k:&str)->Result<Option<bool>,AetherError>{
    p.get(k).map(|v|v.as_bool().ok_or_else(||err(format!("{k} must be Boolean")))).transpose()
}
fn bool3(p:&Value,k:&str)->Result<Option<[bool;3]>,AetherError>{
    let Some(v)=p.get(k) else{return Ok(None)};
    let a=v.as_array().filter(|a|a.len()==3).ok_or_else(||err(format!("{k} length must be 3")))?;
    let mut out=[false;3];for i in 0..3{out[i]=a[i].as_bool().ok_or_else(||err(format!("{k} must consist of Booleans")))?}Ok(Some(out))
}
pub fn configure(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","constraint","constraint_id","name","target_object","influence","axes","invert","use_offset","mute"])?;
    let owner=owner(e,p,true)?;let cid=c_id(&e.scene,owner,p)?;
    let mut stage=e.scene.clone();let mut r=stage.constraints_for(owner)?.iter().find(|r|r.id==cid).unwrap().clone();
    if let Some(v)=p.get("name"){r.name=v.as_str().filter(|s|!s.is_empty()).ok_or_else(||err("Explicit non-empty constraint name required"))?.into();}
    if let Some(v)=p.get("influence"){r.influence=v.as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Finite influence required"))?;}
    if let Some(v)=boolp(p,"mute")?{r.mute=v;}
    match &mut r.kind{
        ObjectConstraintKind::CopyLocation(c)=>{
            if let Some(v)=p.get("target_object"){c.target=if v.is_null(){None}else{Some(name_id(&stage,v)?)};}
            if let Some(v)=bool3(p,"axes")?{c.axes=v}
            if let Some(v)=bool3(p,"invert")?{c.invert=v}
            if let Some(v)=boolp(p,"use_offset")?{c.use_offset=v}
        }
    }
    let out=stage.replace_object_constraint(owner,cid,r)?;
    let st=if out.changed{state(&stage,owner)?}else{state(&e.scene,owner)?};
    commit(e,stage,out.changed,"Configure persistent object constraint")?;
    Ok(json!({"op":"constraint.configure","status":"FINISHED","changed":out.changed,"target_applied":out.target_applied,
        "state":st,"backend":"rust_native"}))
}
pub fn inspect(e:&AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object"])?;state(&e.scene,owner(e,p,false)?)
}


/// Canonical atomic deletion of an explicit set, including persistent owner
/// stacks and surviving constraints whose targets are deleted. Surviving
/// children require explicit reparent handling; never leave dangling IDs.
pub(crate) fn removed_scene(scene:&Scene,ids:&std::collections::BTreeSet<ObjectId>)->Result<Scene,AetherError>{
    if ids.iter().any(|id|!scene.objects.contains_key(id)){return Err(err("Missing object in delete set"))}
    if scene.objects.values().any(|o|!ids.contains(&o.id)&&o.parent.is_some_and(|p|ids.contains(&p))){
        return Err(err("Delete set leaves surviving child objects; explicit reparent context required"))
    }
    let mut stage=scene.clone();let mut pending=ids.clone();
    while !pending.is_empty(){
        let leaves:Vec<_>=pending.iter().filter(|id|!stage.objects.values().any(|o|o.parent==Some(**id))).copied().collect();
        if leaves.is_empty(){return Err(err("Cannot delete cyclic object hierarchy"))}
        for id in leaves{stage.remove_object_checked(id)?;pending.remove(&id);}
    }
    stage.validate_object_constraints()?;Ok(stage)
}
fn named_duplicate(scene:&Scene,src:&str)->Result<String,AetherError>{
    let base=src.rsplit_once('.').filter(|(_,suffix)|suffix.len()>=3&&suffix.bytes().all(|b|b.is_ascii_digit())).map_or(src,|(n,_)|n);
    for i in 1..=99999{
        let n=format!("{base}.{i:03}");
        if n.len()>63{return Err(err("Unique object name exceeds byte budget"))}
        if scene.find_by_name(&n).is_none(){return Ok(n)}
    }Err(err("Object name space exhausted"))
}
pub(crate) fn duplicate(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","new_name","linked"])?;
    let owner=owner(e,p,true)?;
    let old=e.scene.objects[&owner].name.clone();
    let name=match p.get("new_name"){
        Some(v)=>v.as_str().filter(|n|!n.is_empty()&&n.len()<=63&&!n.contains('\0')).ok_or_else(||err("Invalid explicit duplicate object name"))?.to_owned(),
        None=>named_duplicate(&e.scene,&old)?};
    let linked=boolp(p,"linked")?.unwrap_or(false);let mut stage=e.scene.clone();
    let new_id=stage.duplicate_object(owner,&name,linked)?;
    stage.validate_object_constraints()?;
    commit(e,stage,true,"object.duplicate")?;
    Ok(json!({"op":"object.duplicate","status":"FINISHED","changed":true,"object_id":new_id.to_string(),"name":name,
        "backend":"rust_native","limits":"Explicit object duplicate with canonical mesh/modifier/constraint identities; no modal gesture"}))
}
pub(crate) fn delete(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","use_global"])?;
    if boolp(p,"use_global")?.unwrap_or(false){return Err(err("Global multi-scene deletion requires explicit context"))}
    let id=owner(e,p,true)?;let n=e.scene.objects[&id].name.clone();
    let stage=removed_scene(&e.scene,&std::collections::BTreeSet::from([id]))?;
    commit(e,stage,true,"object.delete")?;
    // Name-based editor selection/hide context cannot retain deleted IDs.
    e.w152.selected_objects.remove(&n);
    e.w149.outliner.selected_objects.remove(&n);
    e.w142.hidden_objects.remove(&n);
    e.w142.hidden_render.remove(&n);
    Ok(json!({"op":"object.delete","status":"FINISHED","changed":true,"deleted":n,"backend":"rust_native",
        "limits":"Explicit object deletion, coherent canonical constraint targets and Scene undo; no global editor selection history claim"}))
}


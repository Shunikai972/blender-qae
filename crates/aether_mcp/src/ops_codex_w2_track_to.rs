//! Checked explicit world-TRS Track To application via A5's native kernel.
//! This is an evaluated one-shot transform change, not persisted constraints.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_math::Transform;
use aether_rigging::constraints::track_to::{TrackAxis,track_to_transform};
use serde_json::{json,Value};
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn vec3(v:&Value)->Result<[f64;3],AetherError>{
    let a=v.as_array().filter(|v|v.len()==3).ok_or_else(||err("Explicit three-component vector required"))?;
    let mut r=[0.;3];for i in 0..3{r[i]=a[i].as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Non-finite Track To vector"))?}
    Ok(r)
}
fn axis(s:&str)->Result<TrackAxis,AetherError>{
    let (a,negative)=match s{
        "TRACK_X"=>(0,false),"TRACK_Y"=>(1,false),"TRACK_Z"=>(2,false),
        "TRACK_NEGATIVE_X"=>(0,true),"TRACK_NEGATIVE_Y"=>(1,true),"TRACK_NEGATIVE_Z"=>(2,true),
        _=>return Err(err("Invalid Track To axis"))};
    Ok(TrackAxis{axis:a,negative})
}
pub fn apply(e:&mut AetherEngine,owner_name:&str,p:&Value)->Result<Value,AetherError>{
    for k in p.as_object().ok_or_else(||err("Track To params must be object"))?.keys(){
        if !["object","kind","target_object","target_location","target_rotation_euler","track_axis","up_axis","use_target_z","influence"].contains(&k.as_str()){
            return Err(err(format!("Unsupported Track To parameter {k}")))
        }
    }
    let owners:Vec<_>=e.scene.objects.values().filter(|o|o.name==owner_name).collect();
    if owners.len()!=1{return Err(err("Owner missing or ambiguous"))}
    let owner=owners[0];let id=owner.id;
    if owner.parent.is_some()||e.scene.has_effective_object_constraints_in_ancestry(id)?{
        return Err(err("Track To one-shot application requires explicit unparented TRS without effective persistent constraint stack"))
    }
    let tz=match p.get("use_target_z"){None=>false,Some(v)=>v.as_bool().ok_or_else(||err("use_target_z must be bool"))?};
    let target=if let Some(v)=p.get("target_object"){
        if p.get("target_location").is_some()||p.get("target_rotation_euler").is_some(){return Err(err("Conflicting Track To target contexts"))}
        let n=v.as_str().ok_or_else(||err("target_object must be object name"))?;
        let rows:Vec<_>=e.scene.objects.values().filter(|o|o.name==n).collect();
        if rows.len()!=1{return Err(err("Target absent or ambiguous"))}
        if rows[0].id==id||rows[0].parent.is_some()||e.scene.has_effective_object_constraints_in_ancestry(rows[0].id)?{
            return Err(err("Self-target, parent-relative or effective persistent constrained target requires a different Track To context"))
        }
        rows[0].transform
    }else{
        let location=vec3(p.get("target_location").ok_or_else(||err("Explicit Track To target location or object required"))?)?;
        let rotation_euler=match p.get("target_rotation_euler"){Some(v)=>vec3(v)?,None if tz=>return Err(err("Target Z needs explicit target orientation")),None=>[0.;3]};
        Transform{location,rotation_euler,..Default::default()}
    };
    let track=axis(match p.get("track_axis"){None=>"TRACK_NEGATIVE_Z",Some(v)=>v.as_str().ok_or_else(||err("track_axis must be enum string"))?})?;
    let up=match p.get("up_axis"){None=>1,Some(v)=>match v.as_str(){Some("UP_X")=>0,Some("UP_Y")=>1,Some("UP_Z")=>2,_=>return Err(err("Invalid Track To up axis"))}};
    let influence=match p.get("influence"){None=>1.,Some(v)=>v.as_f64().filter(|v|v.is_finite()&&(0.0..=1.0).contains(v)).ok_or_else(||err("Invalid Track To influence"))?};
    let before=owner.transform;
    let solved=track_to_transform(before,target,track,up,tz,influence)?;
    let changed=solved.to_matrix().m!=before.to_matrix().m;
    if changed{
        let mut staged=e.scene.clone();let obj=staged.objects.get_mut(&id).ok_or_else(||err("Owner missing"))?;
        obj.transform=solved;staged.bump_revision(format!("rig.apply_constraint TRACK_TO '{owner_name}'"));
        if !e.tx.is_active(){e.tx.begin("Track To transform",&e.scene)?;e.tx.commit(&staged)?;}
        e.scene=staged;
    }
    Ok(json!({"object":owner_name,"constraint":"TRACK_TO","transform":solved,"matrix":solved.to_matrix().m,"changed":changed,
        "backend":"rust_native","limits":"Explicit unparented world TRS and one-time application; no persistent constraint binding"}))
}


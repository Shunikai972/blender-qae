//! Explicit one-shot unparented world-TRS constraint application.
//! A5 native kernels are reused without pretending a persistent Blender stack.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_math::Transform;
use aether_rigging::constraints::copy_limits::{self,DistanceMode,EulerOrder,RotationMix,ScaleOffset};
use serde_json::{json,Value};

fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn keys(p:&Value,more:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Constraint params must be object"))?.keys(){
        if !["object","kind","influence"].contains(&k.as_str())&&!more.contains(&k.as_str()){
            return Err(err(format!("Unsupported checked constraint parameter {k}")))
        }
    }Ok(())
}
fn vec3(v:&Value)->Result<[f64;3],AetherError>{
    let a=v.as_array().filter(|v|v.len()==3).ok_or_else(||err("Explicit three-component vector required"))?;
    let mut r=[0.;3];for i in 0..3{r[i]=a[i].as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Non-finite constraint vector"))?}
    Ok(r)
}
fn bool3(p:&Value,k:&str,default:[bool;3])->Result<[bool;3],AetherError>{
    let Some(v)=p.get(k) else{return Ok(default)};
    let a=v.as_array().filter(|a|a.len()==3).ok_or_else(||err(format!("{k} requires exactly three booleans")))?;
    let mut r=[false;3];for i in 0..3{r[i]=a[i].as_bool().ok_or_else(||err(format!("{k} requires bool array")))?}Ok(r)
}
fn flag(p:&Value,k:&str,default:bool)->Result<bool,AetherError>{
    p.get(k).map(|v|v.as_bool().ok_or_else(||err(format!("{k} must be Boolean")))).unwrap_or(Ok(default))
}
fn number(p:&Value,k:&str,default:Option<f64>)->Result<f64,AetherError>{
    match p.get(k){Some(v)=>v.as_f64().filter(|v|v.is_finite()).ok_or_else(||err(format!("{k} must be finite"))),None=>default.ok_or_else(||err(format!("Explicit {k} required")))}
}
fn optional_bounds(p:&Value,k:&str)->Result<[Option<f64>;3],AetherError>{
    let Some(v)=p.get(k) else{return Ok([None;3])};
    let a=v.as_array().filter(|a|a.len()==3).ok_or_else(||err(format!("{k} requires exactly three finite numbers or null")))?;
    let mut out=[None;3];
    for i in 0..3{if !a[i].is_null(){out[i]=Some(a[i].as_f64().filter(|v|v.is_finite()).ok_or_else(||err("Non-finite constraint bound"))?)}}
    Ok(out)
}
fn enumstr<'a>(p:&'a Value,k:&str,default:&'a str)->Result<&'a str,AetherError>{
    p.get(k).map(|v|v.as_str().ok_or_else(||err(format!("{k} must be enum string")))).unwrap_or(Ok(default))
}
fn valid(t:Transform)->bool{
    t.location.iter().chain(&t.rotation_euler).chain(&t.scale).all(|x|x.is_finite())&&
    t.scale.iter().all(|&x|x>0.)&&t.to_matrix().m.iter().flatten().all(|x|x.is_finite())
}
fn object_target(e:&AetherEngine,p:&Value,owner:aether_core::ObjectId,component:&str)->Result<Transform,AetherError>{
    if let Some(v)=p.get("target_object"){
        if p.get(component).is_some(){return Err(err("Conflicting constraint target contexts"))}
        let n=v.as_str().ok_or_else(||err("target_object must be object name"))?;
        let rows:Vec<_>=e.scene.objects.values().filter(|o|o.name==n).collect();
        if rows.len()!=1||rows[0].id==owner||rows[0].parent.is_some(){
            return Err(err("Target absent/ambiguous, self-target, or unsupported parent space"))
        }
        if e.scene.has_effective_object_constraints_in_ancestry(rows[0].id)?{
            return Err(err("One-shot raw target requires no effective persistent constraint stack; inspect evaluated persistent context explicitly"))
        }
        let t=rows[0].transform;if !valid(t){return Err(err("Target is not finite positive world TRS"))}return Ok(t)
    }
    let v=vec3(p.get(component).ok_or_else(||err(format!("Explicit target_object or {component} required")))?)?;
    let t=match component{
        "target_location"=>Transform{location:v,..Default::default()},
        "target_scale"=>Transform{scale:v,..Default::default()},
        "target_rotation_euler"=>Transform{rotation_euler:v,..Default::default()},
        _=>return Err(err("Unsupported target component"))};
    if !valid(t){return Err(err("Invalid explicit target TRS"))}Ok(t)
}

pub fn apply(e:&mut AetherEngine,owner_name:&str,kind:&str,p:&Value)->Result<Value,AetherError>{
    let owners:Vec<_>=e.scene.objects.values().filter(|o|o.name==owner_name).collect();
    if owners.len()!=1{return Err(err("Constraint owner missing or ambiguous"))}
    let owner=owners[0];let id=owner.id;let before=owner.transform;
    if owner.parent.is_some()||!valid(before)||e.scene.has_effective_object_constraints_in_ancestry(id)?{
        return Err(err("Checked one-shot constraint application requires finite unparented world positive TRS without an effective persistent constraint stack"))
    }
    let w=number(p,"influence",Some(1.))?;
    if !(0.0..=1.0).contains(&w){return Err(err("Constraint influence outside [0,1]"))}
    let mut radius=None;let mut solved=match kind{
        "COPY_LOCATION"=>{
            keys(p,&["target_object","target_location","axes","invert","use_offset"])?;
            copy_limits::copy_location_world(before,object_target(e,p,id,"target_location")?,
                bool3(p,"axes",[true;3])?,bool3(p,"invert",[false;3])?,flag(p,"use_offset",false)?,w)?
        }
        "COPY_SCALE"=>{
            keys(p,&["target_object","target_scale","axes","use_make_uniform","power","use_offset","use_add"])?;
            let off=flag(p,"use_offset",false)?;let add=flag(p,"use_add",false)?;
            if add&&!off{return Err(err("use_add requires use_offset for checked COPY_SCALE"))}
            let mode=if !off{ScaleOffset::None}else if add{ScaleOffset::AddLegacy}else{ScaleOffset::Multiply};
            copy_limits::copy_scale_world(before,object_target(e,p,id,"target_scale")?,
                bool3(p,"axes",[true;3])?,flag(p,"use_make_uniform",false)?,number(p,"power",Some(1.))?,mode,w)?
        }
        "COPY_ROTATION"=>{
            keys(p,&["target_object","target_rotation_euler","axes","invert","euler_order","mix_mode"])?;
            let order=match enumstr(p,"euler_order","XYZ")?{
                "XYZ"=>EulerOrder::XYZ,"XZY"=>EulerOrder::XZY,"YXZ"=>EulerOrder::YXZ,"YZX"=>EulerOrder::YZX,
                "ZXY"=>EulerOrder::ZXY,"ZYX"=>EulerOrder::ZYX,_=>return Err(err("Unsupported explicit Euler order"))};
            let mix=match enumstr(p,"mix_mode","REPLACE")?{
                "REPLACE"=>RotationMix::Replace,"ADD"=>RotationMix::Add,"BEFORE"=>RotationMix::Before,"AFTER"=>RotationMix::After,
                "OFFSET"=>RotationMix::OffsetLegacy,_=>return Err(err("Unsupported rotation mix mode"))};
            copy_limits::copy_rotation_transform(before,object_target(e,p,id,"target_rotation_euler")?,
                bool3(p,"axes",[true;3])?,bool3(p,"invert",[false;3])?,order,mix,w)?
        }
        "LIMIT_SCALE"|"LIMIT_LOCATION"=>{
            keys(p,&["min","max"])?;
            if p.get("min").is_none()&&p.get("max").is_none(){return Err(err("Explicit limit bounds arrays required"))}
            let min=optional_bounds(p,"min")?;let max=optional_bounds(p,"max")?;
            if kind=="LIMIT_SCALE"{copy_limits::limit_scale_world(before,min,max,w)?}
            else{
                let mut t=before;
                for i in 0..3{
                    let mut v=t.location[i];if let Some(a)=min[i]{v=v.max(a)}if let Some(b)=max[i]{v=v.min(b)}
                    t.location[i]=t.location[i]*(1.-w)+v*w;
                }t
            }
        }
        "LIMIT_DISTANCE"=>{
            keys(p,&["target_object","target_location","distance","limit_mode"])?;
            let mode=match enumstr(p,"limit_mode","LIMITDIST_INSIDE")?{
                "LIMITDIST_INSIDE"=>DistanceMode::Inside,"LIMITDIST_OUTSIDE"=>DistanceMode::Outside,
                "LIMITDIST_ONSURFACE"=>DistanceMode::OnSurface,_=>return Err(err("Unsupported distance limit mode"))};
            let (t,r)=copy_limits::limit_distance_world(before,object_target(e,p,id,"target_location")?,
                number(p,"distance",None)?,mode,w)?;
            if !r.is_finite(){return Err(err("Non-finite effective limit distance"))}radius=Some(r);t
        }
        "FLOOR"=>{
            keys(p,&["height_z","offset"])?;
            let z=number(p,"height_z",None)?+number(p,"offset",Some(0.))?;
            if !z.is_finite(){return Err(err("Non-finite floor height"))}
            let mut t=before;let v=t.location[2].max(z);t.location[2]=t.location[2]*(1.-w)+v*w;t
        }
        _=>return Err(err(format!("Unsupported checked constraint kind {kind}; no persistent stack or fallback")))
    };
    if !valid(solved){return Err(err("Constraint result is not finite positive world TRS"))}
    // Avoid creating history for zero influence or numerically identical result.
    let before_m=before.to_matrix();let result_m=solved.to_matrix();
    let delta=before_m.m.iter().flatten().zip(result_m.m.iter().flatten()).map(|(a,b)|(a-b).abs()).fold(0.,f64::max);
    if w==0.||delta<=1e-12{solved=before;}
    let changed=solved!=before;
    if changed{
        let mut staged=e.scene.clone();let obj=staged.objects.get_mut(&id).ok_or_else(||err("Owner missing"))?;
        obj.transform=solved;staged.bump_revision(format!("rig.apply_constraint {kind} '{owner_name}'"));
        if !e.tx.is_active(){e.tx.begin("Apply checked constraint transform",&e.scene)?;e.tx.commit(&staged)?;}
        e.scene=staged;
    }
    Ok(json!({"object":owner_name,"constraint":kind,"transform":solved,"matrix":solved.to_matrix().m,"effective_radius":radius,
        "changed":changed,"backend":"rust_native","limits":"Explicit world positive TRS; one-shot evaluated transform, no persistent Blender constraint stack"}))
}


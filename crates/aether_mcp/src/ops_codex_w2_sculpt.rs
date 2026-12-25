//! Explicit mesh Sculpt context and checked A1 kernels. No pseudo mask values
//! or fake voxel/mesh-filter result. Native mode identity is object-scoped.
use crate::AetherEngine;
use aether_core::{AetherError,ObjectId};
use aether_geometry::{Mesh,CustomAttribute,AttributeValues};
use aether_sculpt::mask_filters_w2::{filter_mesh_mask,MaskFilter};
use aether_sculpt::dyntopo_w2::adaptive_detail_constant;
use serde_json::{json,Value};

pub const OPERATORS:&[&str]=&["sculpt.sculptmode_toggle","sculpt.dynamic_topology_toggle","sculpt.mask_filter","sculpt.detail_flood_fill"];
pub fn supports_operator(id:&str)->bool{OPERATORS.contains(&id)}
#[derive(Clone,Debug,Default)]
pub struct SculptContext{active:Option<ObjectId>,dyntopo:bool}
impl SculptContext{pub fn clear(&mut self){self.active=None;self.dyntopo=false;}}
fn err(v:impl Into<String>)->AetherError{AetherError::InvalidInput(v.into())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected sculpt context parameters"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported sculpt parameter {k}")))}
    }Ok(())
}
fn mesh_object(e:&AetherEngine,name:&str)->Result<ObjectId,AetherError>{
    let mut rows=e.scene.objects.values().filter(|o|o.name==name);
    let o=rows.next().ok_or_else(||err("Sculpt object absent"))?;
    if rows.next().is_some()||o.object_type!="MESH"||o.source_mesh.faces.is_empty()||!o.modifiers.is_empty()||e.scene.mesh_users(o.mesh_id)!=1{
        return Err(err("Explicit unique unmodified single-user mesh sculpt object required"))
    }
    Ok(o.id)
}
fn object_from_args(e:&AetherEngine,p:&Value,require_active:bool)->Result<ObjectId,AetherError>{
    let cx=&e.w139.w2_sculpt;
    let id=if let Some(v)=p.get("object"){
        mesh_object(e,v.as_str().ok_or_else(||err("Object name must be string"))?)?
    }else if let Some(id)=cx.active{
        let o=e.scene.objects.get(&id).ok_or_else(||err("Active sculpt object stale"))?;
        mesh_object(e,&o.name)?
    }else{
        let a=&e.w152.selected_objects;let b=&e.w149.outliner.selected_objects;
        if a.len()!=1||a!=b{return Err(err("Explicit active mesh or synchronized single selection required"))}
        mesh_object(e,a.iter().next().unwrap())?
    };
    if require_active&&(cx.active!=Some(id)||!e.w139.sculpt_mode||e.w142.object_mode!="SCULPT"){
        return Err(err("No headless implementation: explicit active SCULPT mesh context required"))
    }
    Ok(id)
}
fn mask(m:&Mesh,require:bool)->Result<Option<(String,Vec<f32>)>,AetherError>{
    let mut rows=m.custom_attributes.iter().filter(|a|matches!(a.name.as_str(),".sculpt_mask"|"sculpt_mask"));
    let Some(a)=rows.next()else{
        return if require{Err(err("No explicit point sculpt mask"))}else{Ok(None)}
    };
    if rows.next().is_some()||a.domain!="POINT"{return Err(err("Ambiguous or invalid sculpt mask attribute"))}
    let AttributeValues::Float(v)=&a.values else{return Err(err("Sculpt mask must be POINT FLOAT"))};
    if v.len()!=m.vertices.len()||v.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v)){return Err(err("Invalid sculpt mask length/value"))}
    Ok(Some((a.name.clone(),v.clone())))
}
fn hide(m:&Mesh,name:&str,domain:&str,n:usize)->Result<Vec<bool>,AetherError>{
    let mut rows=m.custom_attributes.iter().filter(|a|a.name==name);
    let Some(a)=rows.next()else{return Ok(vec![])};
    if rows.next().is_some()||a.domain!=domain{return Err(err(format!("Invalid or ambiguous hidden attribute {name}")))}
    let AttributeValues::Bool(v)=&a.values else{return Err(err("Hidden attribute must be bool"))};
    if v.len()!=n{return Err(err("Hidden attribute length mismatch"))}
    Ok(v.clone())
}
fn set_attr(m:&mut Mesh,name:&str,domain:&str,v:AttributeValues){
    m.custom_attributes.retain(|a|a.name!=name);
    m.custom_attributes.push(CustomAttribute{name:name.into(),domain:domain.into(),values:v});
}
fn set_mask(m:&mut Mesh,name:&str,v:Vec<f32>){set_attr(m,name,"POINT",AttributeValues::Float(v));}
fn bools(v:&Value,n:usize)->Result<Vec<bool>,AetherError>{
    v.as_array().filter(|v|v.len()==n).ok_or_else(||err("Hidden array length mismatch"))?.iter()
        .map(|x|x.as_bool().ok_or_else(||err("Hidden array must be Boolean"))).collect()
}
fn weights(v:&Value,n:usize)->Result<Vec<f32>,AetherError>{
    v.as_array().filter(|v|v.len()==n).ok_or_else(||err("Mask array length mismatch"))?.iter()
        .map(|x|x.as_f64().filter(|v|v.is_finite()&&(0.0..=1.0).contains(v)).map(|v|v as f32).ok_or_else(||err("Mask outside [0,1]"))).collect()
}
fn publish(e:&mut AetherEngine,id:ObjectId,next:Mesh,label:&str)->Result<bool,AetherError>{
    let o=e.scene.objects.get(&id).ok_or_else(||err("Stale sculpt object"))?;
    let mesh_id=o.mesh_id;
    if e.scene.mesh_users(mesh_id)!=1{return Err(err("Sculpt mesh ownership changed"))}
    let a=serde_json::to_value(&o.source_mesh).map_err(|e|err(e.to_string()))?;
    let b=serde_json::to_value(&next).map_err(|e|err(e.to_string()))?;
    if a==b{return Ok(false)}
    let mut staged=e.scene.clone();staged.edit_shared_mesh(mesh_id,|m|{*m=next;Ok(())})?;
    if !e.tx.is_active(){e.tx.begin(label,&e.scene)?;e.tx.commit(&staged)?;}
    e.scene=staged;Ok(true)
}
fn mode_toggle(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object"])?;
    if e.tx.is_active(){return Err(err("Sculpt mode switch cannot mix with scene transaction"))}
    let id=object_from_args(e,p,false)?;
    let cx=&mut e.w139.w2_sculpt;
    if let Some(active)=cx.active{
        if active!=id{return Err(err("Exit current sculpt object before entering another"))}
        cx.active=None;cx.dyntopo=false;e.w139.sculpt_mode=false;e.w142.object_mode="OBJECT".into();
    }else{
        if !matches!(e.w142.object_mode.as_str(),"OBJECT"|""){return Err(err("Exit other object editor mode before sculpt"))}
        cx.active=Some(id);cx.dyntopo=false;e.w139.sculpt_mode=true;e.w142.object_mode="SCULPT".into();
    }
    Ok(json!({"op":"sculpt.sculptmode_toggle","object_id":id.0,"sculpt_mode":e.w139.sculpt_mode,"dyntopo":cx.dyntopo,
        "backend":"rust_native","limits":"Native object-scoped mesh sculpt context, no interactive viewport state"}))
}
fn dyntopo_toggle(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object"])?;
    if e.tx.is_active(){return Err(err("Dyntopo mode switch cannot mix with scene transaction"))}
    let id=object_from_args(e,p,true)?;
    let o=&e.scene.objects[&id];
    if !e.w139.w2_sculpt.dyntopo&&(o.source_mesh.faces.iter().any(|f|f.vertices.len()!=3)||!o.source_mesh.shape_keys.is_empty()){
        return Err(err("Dyntopo transition requires explicit triangulated source without shape keys; no fake mode conversion"))
    }
    let cx=&mut e.w139.w2_sculpt;cx.dyntopo=!cx.dyntopo;
    Ok(json!({"op":"sculpt.dynamic_topology_toggle","object_id":id.0,"dyntopo_enabled":cx.dyntopo,
        "backend":"rust_native","limits":"Explicit native triangulated context; not Blender PBVH transition"}))
}
pub fn tool(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    if id=="sculpt.mask_inspect"{
        keys(p,&["object"])?;
        let oid=object_from_args(e,p,false)?;let m=&e.scene.objects[&oid].source_mesh;
        let active=e.w139.w2_sculpt.active==Some(oid)&&e.w139.sculpt_mode&&e.w142.object_mode=="SCULPT";
        return Ok(json!({"object_id":oid.0,"mask":mask(m,false)?.map(|(_,v)|v),
            "hide_vert":hide(m,".hide_vert","POINT",m.vertices.len())?,
            "hide_poly":hide(m,".hide_poly","FACE",m.faces.len())?,
            "sculpt_active":active,"dyntopo":active&&e.w139.w2_sculpt.dyntopo,
            "backend":"rust_native"}))
    }
    if id!="sculpt.mask_context_set"{return Err(err("Unsupported sculpt tool"))}
    keys(p,&["object","mask","hide_vert","hide_poly"])?;
    let oid=object_from_args(e,p,false)?;
    if e.w139.w2_sculpt.active.is_some_and(|id|id!=oid){return Err(err("Mask context must match the active sculpt object"))}
    let mut next=e.scene.objects[&oid].source_mesh.clone();
    if next.vertices.len()>250_000||next.faces.len()>250_000{return Err(err("Sculpt context budget exceeded"))}
    let existing=mask(&next,false)?;let name=existing.as_ref().map(|(n,_)|n.as_str()).unwrap_or(".sculpt_mask");
    let values=weights(&p["mask"],next.vertices.len())?;
    hide(&next,".hide_vert","POINT",next.vertices.len())?;hide(&next,".hide_poly","FACE",next.faces.len())?;
    if let Some(v)=p.get("hide_vert"){let a=bools(v,next.vertices.len())?;set_attr(&mut next,".hide_vert","POINT",AttributeValues::Bool(a));}
    if let Some(v)=p.get("hide_poly"){let a=bools(v,next.faces.len())?;set_attr(&mut next,".hide_poly","FACE",AttributeValues::Bool(a));}
    set_mask(&mut next,name,values);
    let changed=publish(e,oid,next,"Explicit sculpt point mask/context")?;
    Ok(json!({"object_id":oid.0,"changed":changed,"backend":"rust_native"}))
}
fn mask_filter(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","filter_type","iterations","auto_iteration_count"])?;
    let id=object_from_args(e,p,true)?;
    if e.w139.w2_sculpt.dyntopo{return Err(err("Sculpt mask filter mesh backend requires non-dyntopo context"))}
    let mode=match p.get("filter_type").map(|v|v.as_str()){
        None|Some(Some("SMOOTH"))=>MaskFilter::Smooth,Some(Some("SHARPEN"))=>MaskFilter::Sharpen,
        Some(Some("GROW"))=>MaskFilter::Grow,Some(Some("SHRINK"))=>MaskFilter::Shrink,
        Some(Some("CONTRAST_INCREASE"))=>MaskFilter::ContrastIncrease,Some(Some("CONTRAST_DECREASE"))=>MaskFilter::ContrastDecrease,
        _=>return Err(err("Invalid mesh mask filter enum"))
    };
    let iterations=match p.get("iterations"){None=>1,Some(v)=>v.as_u64().filter(|n|(1..=1000).contains(n)).ok_or_else(||err("Invalid mask iterations"))? as usize};
    let auto=match p.get("auto_iteration_count"){None=>true,Some(v)=>v.as_bool().ok_or_else(||err("auto_iteration_count must be bool"))?};
    let mut m=e.scene.objects[&id].source_mesh.clone();
    let (name,src)=mask(&m,true)?.unwrap();
    let hv=hide(&m,".hide_vert","POINT",m.vertices.len())?;let hf=hide(&m,".hide_poly","FACE",m.faces.len())?;
    let result=filter_mesh_mask(&m,&src,&hv,&hf,mode,iterations,auto).map_err(err)?;
    let n=result.len();if result!=src{set_mask(&mut m,&name,result);}
    let changed=publish(e,id,m,"Sculpt mask filter")?;
    Ok(json!({"op":"sculpt.mask_filter","object_id":id.0,"mask_vertices":n,"changed":changed,"status":"FINISHED","backend":"rust_native"}))
}
fn detail_flood(e:&mut AetherEngine,p:&Value)->Result<Value,AetherError>{
    keys(p,&["object","resolution","passes"])?;
    let id=object_from_args(e,p,true)?;
    if !e.w139.w2_sculpt.dyntopo{return Err(err("No headless implementation: explicit active native dyntopo context required"))}
    let resolution=p.get("resolution").and_then(Value::as_f64).filter(|v|v.is_finite()&&*v>0.0&&*v<=10_000.0)
        .ok_or_else(||err("Explicit constant detail resolution required"))?;
    let passes=match p.get("passes"){None=>4,Some(v)=>v.as_u64().filter(|n|(1..=12).contains(n)).ok_or_else(||err("Invalid detail pass count"))? as usize};
    let o=&e.scene.objects[&id];let scale=o.transform.scale;
    if !o.source_mesh.shape_keys.is_empty(){return Err(err("Dyntopo cannot use shape-key context"))}
    if o.parent.is_some()||scale.iter().any(|v|!v.is_finite()||*v<=0.0||(*v-scale[0]).abs()>1e-8){
        return Err(err("Constant native detail requires finite positive uniform unparented object scale"))
    }
    let mut m=o.source_mesh.clone();
    if hide(&m,".hide_vert","POINT",m.vertices.len())?.iter().any(|v|*v)||hide(&m,".hide_poly","FACE",m.faces.len())?.iter().any(|v|*v){
        return Err(err("Hidden dyntopo context not supported by this scheduler"))
    }
    // Old wave stored a fake singleton POINT bool; only discard the recognizable
    // invalid legacy marker, not a valid authored attribute with the same name.
    let marks:Vec<_>=m.custom_attributes.iter().filter(|a|a.name=="dyntopo_enabled").collect();
    if marks.len()>1||marks.first().is_some_and(|a|!matches!(&a.values,AttributeValues::Bool(v) if a.domain=="POINT"&&v.len()==1&&m.vertices.len()!=1)){
        return Err(err("Unrecognized dyntopo attribute provenance"))
    }
    if !marks.is_empty(){m.custom_attributes.retain(|a|a.name!="dyntopo_enabled");}
    let (mask_name,src)=mask(&m,false)?.unwrap_or_else(||(".sculpt_mask".into(),vec![0.0;m.vertices.len()]));
    let r=adaptive_detail_constant(&m,&src,resolution,scale[0],passes).map_err(err)?;
    let mut next=r.mesh;set_mask(&mut next,&mask_name,r.mask);
    let (nv,nf)=(next.vertices.len(),next.faces.len());
    let changed=publish(e,id,next,"Native constant detail flood")?;
    Ok(json!({"op":"sculpt.detail_flood_fill","object_id":id.0,"vertices":nv,"faces":nf,"splits":r.splits,"collapses":r.collapses,
        "changed":changed,"status":"FINISHED","backend":"rust_native","limits":"Independent conforming split/collapse quality; no exact Blender PBVH topology"}))
}
pub fn execute(e:&mut AetherEngine,id:&str,p:&Value)->Result<Value,AetherError>{
    match id{
        "sculpt.sculptmode_toggle"=>mode_toggle(e,p),"sculpt.dynamic_topology_toggle"=>dyntopo_toggle(e,p),
        "sculpt.mask_filter"=>mask_filter(e,p),"sculpt.detail_flood_fill"=>detail_flood(e,p),
        _=>Err(err("Unknown checked sculpt operator"))
    }
}


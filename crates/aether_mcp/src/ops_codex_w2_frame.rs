//! Explicit request-local frame evaluation on a clone of the real editable scene.
//! No hidden animation fallback, no filesystem access, and no scene mutation.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_scene::frame::{FrameRuntime,FrameOptions,FrameKey};
use serde_json::{json,Value};

fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn options(args:&Value)->Result<FrameOptions,AetherError>{
    let Some(o)=args.get("options") else{return Ok(FrameOptions::default())};
    let obj=o.as_object().ok_or_else(||err("options must be object"))?;
    let mut defaults=serde_json::to_value(FrameOptions::default()).map_err(|e|err(e.to_string()))?;
    let dst=defaults.as_object_mut().ok_or_else(||err("FrameOptions storage invalid"))?;
    for (k,v) in obj{
        if !dst.contains_key(k){return Err(err(format!("Unknown frame option {k}")))}
        dst.insert(k.clone(),v.clone());
    }
    serde_json::from_value(defaults).map_err(|e|err(format!("Invalid frame options: {e}")))
}
pub fn execute(engine:&AetherEngine,args:&Value)->Result<Value,AetherError>{
    for k in args.as_object().ok_or_else(||err("Expected argument object"))?.keys(){
        if !["frame","options","workers"].contains(&k.as_str()){return Err(err(format!("Unknown frame argument {k}")))}
    }
    let frame=args.get("frame").and_then(Value::as_f64).filter(|v|v.is_finite())
        .ok_or_else(||err("Explicit finite frame required"))?;
    let workers=match args.get("workers"){
        None=>2,Some(n)=>n.as_u64().filter(|n|(1..=4).contains(n)).ok_or_else(||err("workers must be integer 1..4"))? as usize
    };
    let options=options(args)?;
    if engine.scene.objects.len()>4096 || engine.scene.objects.values().try_fold(0usize,|n,o|n.checked_add(o.source_mesh.vertices.len())).is_none_or(|n|n>4_000_000){
        return Err(err("Frame query exceeds source scene budget"))
    }
    let mut scene=engine.scene.clone();scene.frame=frame;
    let mut rt=FrameRuntime::default();
    let evaluated=rt.evaluate(&scene,&options,workers)?;
    let mut objects=Vec::new();
    for (&id,o) in &scene.objects{
        let matrix=rt.matrix(id).ok_or_else(||err("Missing evaluated matrix"))?;
        let world=rt.world_mesh(id).ok_or_else(||err("Missing evaluated world mesh"))?;
        let local=rt.local_mesh(id).ok_or_else(||err("Missing evaluated local mesh"))?;
        let bounds=if world.vertices.is_empty(){Value::Null}else{
            let b=world.bounds();
            json!({"min":b.min.to_array(),"max":b.max.to_array()})
        };
        objects.push(json!({"id":id.0,"name":o.name,"matrix":matrix.m,"world_bounds":bounds,
            "local_counts":{"vertices":local.vertices.len(),"faces":local.faces.len()},
            "world_counts":{"vertices":world.vertices.len(),"faces":world.faces.len()},
            "version":rt.version(FrameKey::Matrix(id))}));
    }
    let instances:Vec<_>=rt.instances().iter().map(|i|json!({
        "object":i.object.0,"path":i.path.iter().map(|id|id.0).collect::<Vec<_>>(),
        "matrix":i.matrix.m
    })).collect();
    Ok(json!({"frame":frame,"source_revision":engine.scene.revision.0,"objects":objects,"instances":instances,
        "evaluated_keys":evaluated.len(),"workers":workers,"cache_scope":"request_local",
        "backend":"rust_native","limits":"Explicit options only; does not evaluate arbitrary Blender dependency callbacks"}))
}


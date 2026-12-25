//! Explicit native RNA bindings over actual Scene storage; no scripting or filesystem access.
use crate::AetherEngine;
use aether_core::{AetherError, ObjectId, ModifierId};
use aether_modifiers::ModifierSpec;
use aether_rna::runtime::{Binding, RnaRuntime, RnaValue};
use aether_scene::Scene;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
enum Target { Scene, Object(ObjectId), Bevel(ObjectId,ModifierId) }
fn error(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn str_prop<'a>(v:&'a Value,k:&str)->Result<&'a str,AetherError>{
    v.get(k).and_then(|v|v.as_str()).filter(|s|!s.is_empty()).ok_or_else(||error(format!("Missing {k}")))
}
fn keys(v:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in v.as_object().ok_or_else(||error("Expected object"))?.keys() {
        if !allowed.contains(&k.as_str()){return Err(error(format!("Unknown RNA argument {k}")))}
    }
    Ok(())
}
fn target(scene:&Scene,v:&Value)->Result<Target,AetherError>{
    let ty=str_prop(v,"type")?;
    match ty{
        "SCENE"=>{keys(v,&["type"])?;Ok(Target::Scene)}
        "OBJECT"|"BEVEL_MODIFIER"=>{
            keys(v,if ty=="OBJECT"{&["type","object"][..]}else{&["type","object","modifier"][..]})?;
            let name=str_prop(v,"object")?;
            let mut candidates=scene.objects.values().filter(|o|o.name==name);
            let ob=candidates.next().ok_or_else(||AetherError::NotFound(format!("Object {name}")))?;
            if candidates.next().is_some(){return Err(error("Ambiguous object name"))}
            if ty=="OBJECT"{return Ok(Target::Object(ob.id))}
            let mn=str_prop(v,"modifier")?;
            let mut mods=ob.modifiers.iter().filter(|m|m.name==mn);
            let md=mods.next().ok_or_else(||AetherError::NotFound(format!("Modifier {mn}")))?;
            if mods.next().is_some(){return Err(error("Ambiguous modifier name"))}
            if !matches!(&md.spec,ModifierSpec::Bevel{..}){return Err(error("Target modifier is not Bevel"))}
            Ok(Target::Bevel(ob.id,md.id))
        }
        _=>Err(error(format!("No native RNA binding for target type {ty}"))),
    }
}
fn runtime(t:Target)->Result<(&'static str,RnaRuntime<Scene>),AetherError>{
    let mut rt=RnaRuntime::<Scene>::default();
    let struct_id=match t{
        Target::Object(id)=>{
            for key in ["location","rotation_euler","scale"]{
                let b=Binding {
                    array_len:Some(3),
                    get:Box::new(move|s: &Scene|{
                        let t=s.objects.get(&id).ok_or("Object no longer exists")?.transform;
                        Ok(RnaValue::FloatArray(match key{"location"=>t.location,"scale"=>t.scale,_=>t.rotation_euler}.to_vec()))
                    }),
                    set:Some(Box::new(move|s: &mut Scene,v|{
                        let RnaValue::FloatArray(v)=v else{return Err("Expected float array".into())};
                        let a:[f64;3]=v.try_into().map_err(|_|"Expected three values")?;
                        let t=&mut s.objects.get_mut(&id).ok_or("Object no longer exists")?.transform;
                        match key{"location"=>t.location=a,"scale"=>t.scale=a,_=>t.rotation_euler=a};
                        Ok(())
                    })),
                    update:Some(Box::new(move|s: &mut Scene|{
                        s.bump_revision(format!("RNA Object {id} {key}"));
                        Ok(vec!["TRANSFORM".into()])
                    })),
                };
                rt.register("Object",key,b).map_err(error)?;
            }
            "Object"
        },
        Target::Scene=>{
            rt.register("Scene","frame_current",Binding {
                array_len:None,get:Box::new(|s:&Scene|{
                    if !s.frame.is_finite()||s.frame<0.0{return Err("Unsupported scene frame policy".into())}
                    Ok(RnaValue::Int(s.frame.floor() as i64))
                }),
                set:Some(Box::new(|s:&mut Scene,v|{
                    let RnaValue::Int(v)=v else{return Err("Expected integer frame".into())};
                    // Negative-frame UI preferences are not represented in this IR.
                    if v<0||!s.frame.is_finite()||s.frame<0.0{return Err("Negative-frame preferences or invalid time context".into())}
                    s.frame=v as f64+(s.frame-s.frame.floor());Ok(())
                })),
                update:Some(Box::new(|s:&mut Scene|{s.bump_revision("RNA Scene frame_current");Ok(vec!["TIME".into()])})),
            }).map_err(error)?;
            "Scene"
        },
        Target::Bevel(id,mid)=>{
            for key in ["width","segments"]{
                rt.register("BevelModifier",key,Binding {
                    array_len:None,
                    get:Box::new(move|s:&Scene|{
                        let obj=s.objects.get(&id).ok_or("Object no longer exists")?;
                        let m=obj.modifiers.iter().find(|m|m.id==mid).ok_or("Modifier no longer exists")?;
                        let ModifierSpec::Bevel{width,segments,..}=&m.spec else{return Err("Not a Bevel modifier".into())};
                        Ok(if key=="width"{RnaValue::Float(*width)}else{RnaValue::Int(*segments as i64)})
                    }),
                    set:Some(Box::new(move|s:&mut Scene,v|{
                        let obj=s.objects.get_mut(&id).ok_or("Object no longer exists")?;
                        let m=obj.modifiers.iter_mut().find(|m|m.id==mid).ok_or("Modifier no longer exists")?;
                        let ModifierSpec::Bevel{width,segments,..}=&mut m.spec else{return Err("Not a Bevel modifier".into())};
                        match (key,v){
                            ("width",RnaValue::Float(v))=>*width=v,
                            ("segments",RnaValue::Int(v))=>*segments=u32::try_from(v).map_err(|_|"Invalid segment count")?,
                            _=>return Err("RNA property type mismatch".into())
                        }
                        Ok(())
                    })),
                    update:Some(Box::new(move|s:&mut Scene|{
                        s.bump_revision(format!("RNA Modifier {mid} {key}"));Ok(vec!["GEOMETRY".into()])
                    })),
                }).map_err(error)?;
            }
            "BevelModifier"
        }
    };
    Ok((struct_id,rt))
}

pub fn execute(engine:&mut AetherEngine,tool:&str,args:&Value)->Result<Value,AetherError>{
    let read=tool=="rna.bound_get";
    if !read&&tool!="rna.bound_set_batch"{return Err(error("Unknown RNA bound tool"))}
    keys(args,if read{&["target","properties"][..]}else{&["target","writes"][..]})?;
    let t=target(&engine.scene,args.get("target").ok_or_else(||error("Missing RNA target"))?)?;
    let (struct_id,rt)=runtime(t)?;
    if read{
        let props=args.get("properties").and_then(Value::as_array).filter(|v|!v.is_empty()&&v.len()<=16)
            .ok_or_else(||error("properties must be a non-empty bounded array"))?;
        let mut values=serde_json::Map::new();
        for p in props{
            let key=p.as_str().ok_or_else(||error("Property name must be string"))?;
            values.insert(key.to_owned(),json!(rt.read(&engine.scene,struct_id,key).map_err(error)?));
        }
        return Ok(json!({"struct":struct_id,"values":values,"backend":"rust_native"}))
    }
    let writes=args.get("writes").and_then(Value::as_array).filter(|v|!v.is_empty()&&v.len()<=32)
        .ok_or_else(||error("writes must be a non-empty bounded array"))?;
    let edits=writes.iter().map(|w|{
        keys(w,&["property","value"])?;
        let key=str_prop(w,"property")?;
        let value=serde_json::from_value::<RnaValue>(w.get("value").ok_or_else(||error("Missing RNA value"))?.clone())
            .map_err(|e|error(e.to_string()))?;
        Ok((struct_id,key,value))
    }).collect::<Result<Vec<_>,AetherError>>()?;
    let mut staged=engine.scene.clone();
    let events=rt.write_batch(&mut staged,&edits).map_err(error)?;
    let mut values=serde_json::Map::new();
    for (_,key,_) in &edits {values.insert((*key).to_owned(),json!(rt.read(&staged,struct_id,key).map_err(error)?));}
    let outer=engine.tx.is_active();
    if !outer{
        engine.tx.begin("RNA bound batch",&engine.scene)?;
        engine.tx.commit(&staged)?;
    }
    engine.scene=staged;
    let updates:Vec<_>=events.into_iter().map(|e|json!({
        "struct":e.struct_id,"property":e.property_id,"recalc":e.recalc
    })).collect();
    Ok(json!({"struct":struct_id,"values":values,"updates":updates,
        "outer_transaction":outer,"revision":engine.scene.revision.0,"backend":"rust_native"}))
}


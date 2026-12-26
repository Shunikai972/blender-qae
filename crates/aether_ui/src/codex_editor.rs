#![forbid(unsafe_code)]
use super::*;
use serde_json::Value;

pub(super) fn state(e:&AetherEngine)->Value {
    let objects:Vec<_>=e.scene.objects.values().map(|o|json!({
        "id":o.id.to_string(),"name":o.name,"collection":o.collection,"location":o.transform.location,
        "type":o.object_type,"vertices":o.source_mesh.vertices.len(),
        "stack":o.modifiers.iter().map(|m|json!([m.name,m.enabled])).collect::<Vec<_>>()
    })).collect();
    json!({"objects":objects,"frame":e.scene.frame,"revision":e.scene.revision.0,"fps":e.scene.fps})
}

fn invalid()->AetherError { AetherError::InvalidInput("Commande ou sélection invalide".into()) }

fn edit(e:&mut AetherEngine,parts:&[&str])->Result<(),AetherError>{
    match parts {
        ["load"]=>{
            let file=e.repo_root.join("codex_supervision.aether.json");
            e.scene=aether_scene::Scene::load_json_checked(&file,128*1024*1024)?;
        }
        ["frame",v]=>{
            let frame=v.parse::<i32>().map_err(|_|invalid())?;
            if !(-1048574..=1048574).contains(&frame){return Err(invalid())}
            e.scene.frame=frame as f64;
            e.scene.bump_revision(format!("Frame {frame}"));
        }
        [op,ids,arg]=>{
            // The browser uses strings ("obj:<u64>"), never lossy JS numbers or row offsets.
            // Retain legacy numeric slots for callers of the old explicit command API.
            let by_id=ids.starts_with("obj:");
            let keys=ids.split(',').map(|id|{
                if by_id {
                    let raw=id.strip_prefix("obj:").and_then(|v|v.parse::<u64>().ok()).ok_or_else(invalid)?;
                    let key=aether_core::ObjectId(raw);
                    e.scene.objects.contains_key(&key).then_some(key).ok_or_else(invalid)
                } else {
                    let i=id.parse::<usize>().map_err(|_|invalid())?;
                    e.scene.objects.keys().nth(i).copied().ok_or_else(invalid)
                }
            }).collect::<Result<std::collections::BTreeSet<_>,_>>()?;
            // Tool callbacks below still take names. If a custom scene has duplicate
            // names, never dispatch against a different object than the selected ID.
            if keys.iter().any(|k| e.scene.find_by_name(&e.scene.objects[k].name).is_none_or(|o|o.id!=*k)){
                return Err(invalid());
            }
            let names=keys.iter().map(|k|e.scene.objects[k].name.clone()).collect::<Vec<_>>();
            for name in names {
                match *op{
                    "x"|"y"|"z"=>{
                        let v=arg.parse::<f64>().map_err(|_|invalid())?;
                        if !v.is_finite() || v.abs()>100. {return Err(invalid())}
                        let mut delta=[0.;3];
                        delta[match *op{"x"=>0,"y"=>1,_=>2}]=v;
                        e.scene.translate_object(&name,delta)?;
                    }
                    "add" if matches!(*arg,"BEVEL"|"MIRROR"|"SOLIDIFY")=>{
                        e.call_tool("modifier.add",&json!({"object":name,"type":arg}))?;
                    }
                    "toggle"|"remove"|"up"=>{
                        let i=arg.parse::<usize>().map_err(|_|invalid())?;
                        let stack=&mut e.scene.find_by_name_mut(&name).ok_or_else(invalid)?.modifiers;
                        if i>=stack.len(){return Err(invalid())}
                        match *op{
                            "toggle"=>stack[i].enabled=!stack[i].enabled,
                            "remove"=>{stack.remove(i);}
                            _ if i>0=>stack.swap(i,i-1),
                            _=>return Err(invalid())
                        }
                        e.scene.bump_revision(format!("{op} {name} #{i}"));
                    }
                    _=>return Err(invalid())
                }
            }
        }
        _=>return Err(invalid())
    }
    Ok(())
}

pub(super) fn run(e:&mut AetherEngine,cmd:&str)->Result<Value,AetherError>{
    match cmd {
        "undo"|"redo"=>return e.call_tool(&format!("transaction.{cmd}"),&json!({})),
        "validate"=>return e.call_tool("validate.scene",&json!({})),
        "save"=>{
            e.scene.save_json_atomic(&e.repo_root.join("codex_supervision.aether.json"))?;
            return Ok(json!("codex_supervision.aether.json"))
        }
        "cube"=>return handle_interactive_mutation(e,"/api/create/Cube/1.0")
            .and_then(|s|serde_json::from_str::<Value>(&s).ok()).filter(|v|v["ok"]==true).ok_or_else(invalid),
        _=>{}
    }
    e.call_tool("transaction.begin",&json!({"label":"UI"}))?;
    let result=edit(e,&cmd.split('/').collect::<Vec<_>>()).and_then(|_|e.call_tool("transaction.commit",&json!({})));
    if result.is_err(){e.call_tool("transaction.rollback",&json!({}))?;}
    result
}

#[test]
fn editor_roundtrip(){
    let dir=std::env::temp_dir().join(format!("codex_editor_{}",std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut e=AetherEngine::new(&dir);
    for cmd in ["cube","cube","x/0,1/2","add/0/BEVEL","save","frame/16","toggle/0/0","undo","redo"]{run(&mut e,cmd).unwrap();}
    let s=state(&e);
    assert_eq!(s["frame"],16.);
    assert_eq!(s["objects"][1]["location"][0],3.5);
    assert_eq!(s["objects"][0]["stack"][0][1],false);
    assert!(run(&mut e,"remove/0,1/0").is_err());
    assert_eq!(s,state(&e));
    assert!(run(&mut e,"x/1/NaN").is_err());
    run(&mut e,"load").unwrap();
    assert_eq!(state(&e)["objects"][0]["stack"][0][1],true);
    std::fs::remove_file(dir.join("codex_supervision.aether.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn editor_stable_selection_after_rows_shift() {
    let mut e=AetherEngine::new(std::env::temp_dir());
    for _ in 0..3{run(&mut e,"cube").unwrap();}
    let ids=e.scene.objects.keys().copied().collect::<Vec<_>>();
    let state_before=state(&e);
    assert_eq!(state_before["objects"][2]["id"],ids[2].to_string());
    e.scene.remove_object_checked(ids[0]).unwrap();
    let before=e.scene.objects[&ids[2]].transform.location;
    let other=e.scene.objects[&ids[1]].transform.location;
    run(&mut e,&format!("y/{}/1.25",ids[2])).unwrap();
    assert_eq!(e.scene.objects[&ids[2]].transform.location,[before[0],before[1]+1.25,before[2]]);
    assert_eq!(e.scene.objects[&ids[1]].transform.location,other);
    let unchanged=state(&e);
    assert!(run(&mut e,&format!("z/{},{}/1",ids[2],ids[0])).is_err());
    assert_eq!(state(&e),unchanged);
}

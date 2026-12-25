//! Exercise actual MCP JSON-RPC endpoint on a synthetic, non-media-driven VSE timeline.
use aether_mcp::AetherEngine;
use aether_sequencer::SequenceTimeline;
use serde_json::{json,Value};
use std::io::{self, Read};

fn state(e:&AetherEngine)->Value{
    let mut strips=e.sequencer.strips.clone();
    strips.sort_by(|a,b|a.name.cmp(&b.name));
    let rows:Vec<_>=strips.iter().map(|s|json!({
        "name":s.name,"start":s.frame_start,"end":s.frame_end(),"channel":s.channel,
        "opacity":s.opacity,"source_ref":s.source_ref,"muted":s.muted,"locked":s.locked,
        "selected":e.w143.seq.selected_strips.contains(&s.name),
        "left":e.w143.seq.selected_left_handles.contains(&s.name),"right":e.w143.seq.selected_right_handles.contains(&s.name)
    })).collect();
    json!(rows)
}
fn call(e:&mut AetherEngine,id:&str,p:Value,n:u32)->Value{
    e.handle_jsonrpc(&json!({"jsonrpc":"2.0","id":n,"method":"tools/call",
        "params":{"name":"operator.execute","arguments":{"idname":id,"params":p}}})).unwrap()["result"].clone()
}
fn rna_call(e:&mut AetherEngine,name:&str,args:Value,n:u32)->Value{
    e.handle_jsonrpc(&json!({"jsonrpc":"2.0","id":n,"method":"tools/call",
        "params":{"name":name,"arguments":args}})).unwrap()["result"].clone()
}
fn rna_cases(fs:&[Value])->Vec<Value>{
    let mut cases=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        e.scene.add_object("RNAFixture",aether_geometry::Mesh::create_box("RNAFixture",[2.,2.,2.]),Default::default());
        e.scene.add_modifier("RNAFixture","Bevel",aether_modifiers::ModifierSpec::Bevel{
            width:0.1,segments:1,affect:"EDGES".into()
        }).unwrap();
        e.scene.frame=9.25;
        let before=serde_json::to_value(&e.scene).unwrap();
        let reply=rna_call(&mut e,"rna.bound_set_batch",json!({"target":x["target"],"writes":x["writes"]}),1);
        let props:Vec<_>=x["writes"].as_array().unwrap().iter().map(|w|w["property"].clone()).collect();
        let read=rna_call(&mut e,"rna.bound_get",json!({"target":x["target"],"properties":props}),2);
        let frame=e.scene.frame;
        let after=serde_json::to_value(&e.scene).unwrap();
        let undo=rna_call(&mut e,"transaction.undo",json!({}),3);
        let u=undo["isError"]==false && serde_json::to_value(&e.scene).unwrap()==before;
        let redo=rna_call(&mut e,"transaction.redo",json!({}),4);
        let r=redo["isError"]==false && serde_json::to_value(&e.scene).unwrap()==after;
        cases.push(json!({"id":x["id"],"reply":reply,"read":read,"frame_float":frame,"undo":u,"redo":r}));
    }
    cases
}
fn pcm_cases(fs:&[Value])->Vec<Value>{
    fs.iter().map(|f|{
        let hex=f["data"].as_str().unwrap();
        assert!(hex.is_ascii() && hex.len()%2==0 && hex.len()<=256_000);
        let b:Vec<_>=(0..hex.len()).step_by(2).map(|i|u8::from_str_radix(&hex[i..i+2],16).unwrap()).collect();
        let data=aether_audio::pcm_w2::decode_wav(&b,65536).unwrap();
        let frames=aether_audio::pcm_w2::validate(&data,65536).unwrap();
        json!({"id":f["id"],"specs":[data.sample_rate,data.channels as u32],"sample_count":data.samples.len(),
            "frames":frames,"max_abs":data.samples.iter().fold(0.0f32,|a,&x|a.max(x.abs()))})
    }).collect()
}
fn selection_state(e:&AetherEngine,node:bool)->Value{
    if node{
        json!({"selected":e.w152.w2_selected_nodes.get("FixtureTree").cloned().unwrap_or_default(),
            "nodes":e.node_trees["FixtureTree"].nodes.iter().map(|n|&n.id).collect::<Vec<_>>()})
    }else{
        json!({"objects":e.scene.objects.values().map(|o|&o.name).collect::<Vec<_>>(),
            "selected":e.w152.selected_objects,"hidden":e.w142.hidden_objects})
    }
}
fn selection_cases(fs:&[Value])->Vec<Value>{
    let mut cases=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let op=x["op"].as_str().unwrap();let node=op.starts_with("node.");
        let selected=serde_json::from_value::<std::collections::BTreeSet<String>>(x["selected"].clone()).unwrap();
        if node{
            let mut t=aether_nodes::NodeTree::new("FixtureTree","ShaderNodeTree");
            for n in x["names"].as_array().unwrap().iter().map(|v|v.as_str().unwrap()){
                t.add_node(n,n,aether_nodes::NodeKind::ValueFloat{value:1.0});
            }
            e.node_trees.insert("FixtureTree".into(),t);e.w152.w2_selected_nodes.insert("FixtureTree".into(),selected);
        }else{
            for n in x["names"].as_array().unwrap().iter().map(|v|v.as_str().unwrap()){
                e.scene.add_object(n,aether_geometry::Mesh::new(n,Vec::new(),Vec::new()),Default::default());
            }
            e.w152.selected_objects=selected.clone();e.w149.outliner.selected_objects=selected;
            e.w142.hidden_objects=serde_json::from_value(x["hidden"].clone()).unwrap();
        }
        let initial=selection_state(&e,node);
        let reply=call(&mut e,op,x["params"].clone(),2);
        let final_state=selection_state(&e,node);
        let editor=if node{"NODE"}else{"OBJECT"};
        let u=call(&mut e,"ed.undo",json!({"editor":editor}),3);
        let undo_state=selection_state(&e,node);
        let r=call(&mut e,"ed.redo",json!({"editor":editor}),4);
        let redo_state=selection_state(&e,node);
        let changed=initial!=final_state;
        let undo=undo_state==initial&&u["isError"]==!changed;
        let redo=redo_state==final_state&&r["isError"]==!changed;
        cases.push(json!({"id":x["id"],"initial":initial,"final":final_state,"reply":reply,"undo":undo,"redo":redo,
            "undo_reply":u,"redo_reply":r}));
    }
    cases
}
fn clip_state(e:&AetherEngine)->Value{
    json!(e.w149.clip.tracks.iter().map(|t|json!({
        "name":t.name,"selected":t.selected,"markers":t.markers,
        "settings":t.w2_settings,"marker_windows":t.w2_marker_windows
    })).collect::<Vec<_>>())
}
fn clip_cases(fs:&[Value])->Vec<Value>{
    let mut cases=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        for v in x["tracks"].as_array().unwrap(){
            // Real MCP add-marker initializes explicit metadata. The remaining
            // marker frames emulate data already imported into the track IR.
            let name=v["name"].as_str().unwrap();let fr=1;
            let add=call(&mut e,"clip.add_marker",json!({"name":name,"frame":fr,
                "location":v["markers"]["1"],"track_settings":v["settings"],"marker_window":v["marker_windows"]["1"]}),1);
            assert_eq!(add["isError"],false, "{add}");
            let t=e.w149.clip.tracks.last_mut().unwrap();
            t.markers=serde_json::from_value(v["markers"].clone()).unwrap();
            t.w2_marker_windows=serde_json::from_value(v["marker_windows"].clone()).unwrap();
            t.selected=v["selected"].as_bool().unwrap();
        }
        e.w149.clip.w2_active_track=x["active_track"].as_str().map(str::to_owned);
        let initial=clip_state(&e);
        let reply=call(&mut e,"clip.track_settings_to_track",json!({"frame":x["frame"]}),2);
        let final_state=clip_state(&e);
        let u=call(&mut e,"ed.undo",json!({"editor":"CLIP"}),3);
        let undo_state=clip_state(&e);
        let r=call(&mut e,"ed.redo",json!({"editor":"CLIP"}),4);
        let redo_state=clip_state(&e);let changed=initial!=final_state;
        let undo=undo_state==initial&&u["isError"]==!changed;
        let redo=redo_state==final_state&&r["isError"]==!changed;
        let describe=e.call_tool("operator.describe",&json!({"idname":"clip.track_settings_to_track"})).unwrap();
        cases.push(json!({"id":x["id"],"initial":initial,"final":final_state,"reply":reply,"undo":undo,"redo":redo,"description":describe}));
    }
    cases
}
fn frame_cases(fs:&[Value])->Vec<Value>{
    use aether_scene::frame::{FrameOptions,TransformKey,CopyLocation,CollectionInstance};
    use aether_math::{Transform,Mat4,Vec3};
    let mut e=AetherEngine::new(std::env::current_dir().unwrap());
    let empty=aether_geometry::Mesh::new("Empty",vec![],vec![]);
    let mesh=aether_geometry::Mesh::new("FixtureMesh",vec![[-1.,-1.,-1.],[1.,-1.,-1.],[-1.,1.,1.]],vec![
        aether_geometry::Face{vertices:vec![0,1,2],smooth:false,material_index:0}
    ]);
    let at=|x|Transform{location:[x,0.,0.],..Default::default()};
    let p=e.scene.add_object("Parent",empty.clone(),at(2.));
    let c=e.scene.add_object("Child",mesh.clone(),at(1.));
    let copy=e.scene.add_object("Copy",mesh,at(0.));
    let root=e.scene.add_object("Instancer",empty,at(10.));
    e.scene.set_parent(c,Some(p)).unwrap();
    let mut fo=FrameOptions::default();
    fo.parent_inverse.insert(c,Mat4::from_trs(Vec3::new(-0.5,0.,0.),Vec3::new(0.,0.,0.),Vec3::new(1.,1.,1.)));
    fo.tracks.insert(p,vec![TransformKey{frame:1.,transform:at(2.)},TransformKey{frame:11.,transform:at(6.)}]);
    fo.copy_location.insert(copy,vec![CopyLocation{target:c,axes:[true,false,false],invert:[false;3],use_offset:false,influence:0.5}]);
    fo.collections.insert(root,CollectionInstance{members:vec![copy],offset:[0.25,0.,0.]});fo.root_instancers.push(root);
    let initial=serde_json::to_value(&e.scene).unwrap();
    fs.iter().map(|f|{
        let response=rna_call(&mut e,"scene.evaluate_frame",json!({"frame":f,"options":fo}),1);
        json!({"frame":f,"reply":response,"source_unchanged":serde_json::to_value(&e.scene).unwrap()==initial})
    }).collect()
}
fn drop_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let fixture_root=x.get("fixture_root").and_then(Value::as_str).map(std::path::PathBuf::from).unwrap_or_else(||std::env::current_dir().unwrap());
        let mut e=AetherEngine::new(fixture_root);
        for n in x["existing"].as_array().unwrap().iter().map(|v|v.as_str().unwrap()){
            e.scene.add_object(n,aether_geometry::Mesh::new(n,vec![],vec![]),Default::default());
        }
        let before=serde_json::to_value(&e.scene).unwrap();
        let reply=call(&mut e,"wm.drop_import_file",x["params"].clone(),2);
        let mut objects:Vec<_>=e.scene.objects.values().filter(|o|!o.source_mesh.faces.is_empty()).map(|o|json!({
            "name":o.name,"vertices":o.source_mesh.vertices,"faces":o.source_mesh.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
            "selected":e.w152.selected_objects.contains(&o.name)
        })).collect();
        objects.sort_by(|a,b|a["name"].as_str().cmp(&b["name"].as_str()));
        let after=serde_json::to_value(&e.scene).unwrap();
        let undo=call(&mut e,"ed.undo",json!({"editor":"DROP_IMPORT"}),3);
        let u=undo["isError"]==false && serde_json::to_value(&e.scene).unwrap()==before;
        let redo=call(&mut e,"ed.redo",json!({"editor":"DROP_IMPORT"}),4);
        let r=redo["isError"]==false && serde_json::to_value(&e.scene).unwrap()==after;
        let describe=e.call_tool("operator.describe",&json!({"idname":"wm.drop_import_file"})).unwrap();
        result.push(json!({"id":x["id"],"objects":objects,"reply":reply,"undo":u,"redo":r,"description":describe,"unchanged":before==after}));
    }
    result
}
fn main(){
    let mut input=String::new();io::stdin().read_to_string(&mut input).unwrap();
    let request:Value=serde_json::from_str(&input).unwrap();
    if let Some(fs)=request.get("frame_mcp").and_then(Value::as_array){
        println!("{}",json!(frame_cases(fs)));return
    }
    if let Some(fs)=request.get("drop_fixtures").and_then(Value::as_array){
        println!("{}",json!(drop_cases(fs)));return
    }
    if let Some(fs)=request.get("selection_fixtures").and_then(Value::as_array){
        println!("{}",json!(selection_cases(fs)));return
    }
    if let Some(fs)=request.get("clip_fixtures").and_then(Value::as_array){
        println!("{}",json!(clip_cases(fs)));return
    }
    if let Some(fs)=request.get("pcm_fixtures").and_then(Value::as_array){
        println!("{}",json!(pcm_cases(fs)));return
    }
    if let Some(fs)=request.get("rna_fixtures").and_then(Value::as_array){
        println!("{}",json!(rna_cases(fs)));return
    }
    let f:Vec<Value>=serde_json::from_value(request).unwrap();
    let mut e=AetherEngine::new(std::env::current_dir().unwrap());
    let mut cases=Vec::new();
    for x in f {
        e.sequencer=serde_json::from_value::<SequenceTimeline>(x["timeline"].clone()).unwrap();
        e.w143.seq=Default::default();
        e.w143.seq.selected_strips=serde_json::from_value(x["selected"].clone()).unwrap();
        e.w163.selected_strips=e.w143.seq.selected_strips.clone();
        e.w143.seq.selected_left_handles=serde_json::from_value(x.get("left").cloned().unwrap_or_else(||json!([]))).unwrap();
        e.w143.seq.selected_right_handles=serde_json::from_value(x.get("right").cloned().unwrap_or_else(||json!([]))).unwrap();
        let initial=state(&e);
        let start=std::time::Instant::now();
        let response=call(&mut e,x["op"].as_str().unwrap(),x["params"].clone(),2);
        let dt=start.elapsed().as_secs_f64()*1000.;
        let final_state=state(&e);
        let mut undo=None;let mut redo=None;
        if response["isError"]==false {
            let ur=call(&mut e,"ed.undo",json!({"editor":"SEQUENCER"}),3);
            undo=Some(json!({"response":ur,"state":state(&e)}));
            let rr=call(&mut e,"ed.redo",json!({"editor":"SEQUENCER"}),4);
            redo=Some(json!({"response":rr,"state":state(&e)}));
        }
        let status=e.call_tool("operator.describe",&json!({"idname":x["op"]})).unwrap();
        cases.push(json!({"id":x["id"],"initial":initial,"final":final_state,"reply":response,
            "undo":undo,"redo":redo,"description":status,"elapsed_ms":dt}));
    }
    println!("{}",json!(cases));
}


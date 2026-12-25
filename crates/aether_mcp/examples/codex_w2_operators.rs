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

fn gp_snap(v:&Value)->Value{
    let data=&v["structuredContent"];let sel=data["selected"].as_array().unwrap();
    json!(data["drawing"]["strokes"].as_array().unwrap().iter().enumerate().map(|(i,s)|json!({
        "points":s["points"],"radii":s["radii"],"opacities":s["opacities"],"colors":s["colors"],
        "cyclic":s["cyclic"],"material_index":s["material_index"],"selected":sel.iter().any(|x|x.as_u64()==Some(i as u64))
    })).collect::<Vec<_>>())
}
fn gp_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let frame=x["frame"].clone();let args=json!({"frame":frame});
        let setup=rna_call(&mut e,"gp.drawing_set",json!({"frame":frame,"layer":"Layer","materials":["A","B"],
            "drawing":{"frame":frame,"strokes":x["strokes"]},"selected":x["selected"]}),1);
        assert!(setup["isError"]==false,"GP setup: {setup}");
        let before=rna_call(&mut e,"gp.drawing_inspect",args.clone(),2);
        let mut p=x["params"].clone();p["frame"]=frame;
        let op=x["op"].as_str().unwrap();
        let reply=call(&mut e,op,p,3);
        let after=rna_call(&mut e,"gp.drawing_inspect",args.clone(),4);
        let initial=gp_snap(&before);let end=gp_snap(&after);
        let h1=&before["structuredContent"]["undo_depth"];let h2=&after["structuredContent"]["undo_depth"];
        let (undo,redo)=if initial!=end && reply["isError"]==false {
            let ur=call(&mut e,"ed.undo",json!({"editor":"GREASE_PENCIL"}),5);
            let u=rna_call(&mut e,"gp.drawing_inspect",args.clone(),6);
            let rr=call(&mut e,"ed.redo",json!({"editor":"GREASE_PENCIL"}),7);
            let r=rna_call(&mut e,"gp.drawing_inspect",args.clone(),8);
            (ur["isError"]==false&&u["structuredContent"]["drawing"]==before["structuredContent"]["drawing"]
             &&u["structuredContent"]["selected"]==before["structuredContent"]["selected"],
             rr["isError"]==false&&r["structuredContent"]["drawing"]==after["structuredContent"]["drawing"]
             &&r["structuredContent"]["selected"]==after["structuredContent"]["selected"])
        }else{
            // A no-op FINISHED leaves the previous drawing_set history intact;
            // it must not create another history step or erase a prior redo.
            (h1==h2&&before["structuredContent"]["drawing"]==after["structuredContent"]["drawing"]&&initial==end,
             before["structuredContent"]["redo_depth"]==after["structuredContent"]["redo_depth"])
        };
        let draw=&after["structuredContent"]["drawing"]["strokes"];
        let originals=x["strokes"].as_array().unwrap();
        let mut attrs_ok=true;
        for (i,s) in originals.iter().enumerate(){
            attrs_ok&=draw[i]==*s;
        }
        let mut k=originals.len();
        for j in x["selected"].as_array().unwrap(){
            let src=&originals[j.as_u64().unwrap() as usize];let dst=&draw[k];
            attrs_ok&=["radii","opacities","colors","uvs","weights","cyclic","material_index"].iter().all(|v|src[*v]==dst[*v]);k+=1;
        }
        let description=e.call_tool("operator.describe",&json!({"idname":op})).unwrap();
        result.push(json!({"id":x["id"],"initial":initial,"final":end,"reply":reply,"undo":undo,"redo":redo,
            "attributes_preserved":attrs_ok,"description":description}));
    }
    result
}


fn track_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let owner: aether_math::Transform=serde_json::from_value(x["owner"].clone()).unwrap();
        let target: aether_math::Transform=serde_json::from_value(x["target"].clone()).unwrap();
        let m=aether_geometry::Mesh::new("Track",vec![],vec![]);
        let oid=e.scene.add_object("Owner",m.clone(),owner);e.scene.add_object("Target",m,target);
        let before=serde_json::to_value(&e.scene).unwrap();
        let mut p=x["params"].clone();p["object"]=json!("Owner");p["kind"]=x.get("kind").cloned().unwrap_or_else(||json!("TRACK_TO"));
        let reply=rna_call(&mut e,"rig.apply_constraint",p,1);
        let matrix=e.scene.objects[&oid].transform.to_matrix().m;
        let after=serde_json::to_value(&e.scene).unwrap();
        let (undo,redo)=if before!=after {
            let ur=rna_call(&mut e,"transaction.undo",json!({}),2);
            let u=ur["isError"]==false&&before==serde_json::to_value(&e.scene).unwrap();
            let rr=rna_call(&mut e,"transaction.redo",json!({}),3);
            (u,rr["isError"]==false&&after==serde_json::to_value(&e.scene).unwrap())
        }else{
            let ur=rna_call(&mut e,"transaction.undo",json!({}),2);
            let rr=rna_call(&mut e,"transaction.redo",json!({}),3);
            (ur["isError"]==true&&before==serde_json::to_value(&e.scene).unwrap(),
             rr["isError"]==true&&after==serde_json::to_value(&e.scene).unwrap())
        };
        result.push(json!({"id":x["id"],"matrix":matrix,"reply":reply,"undo":undo,"redo":redo}));
    }
    result
}
fn slotted_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let create=call(&mut e,"object.armature_add",json!({"name":"Rig"}),1);
        assert!(create["isError"]==false,"armature fixture actual MCP creation failed: {create}");
        let oid=e.scene.find_by_name("Rig").unwrap().id.0;
        let sel=call(&mut e,"object.select_all",json!({"action":"SELECT"}),2);
        assert!(sel["isError"]==false,"armature actual MCP selection failed: {sel}");
        let mut binding=x["binding"].clone();binding["object_id"]=json!(oid);binding["armature"]=json!("Rig");
        let setup=rna_call(&mut e,"animation.slotted_configure",json!({"actions":x["actions"],"bindings":[binding]}),3);
        assert!(setup["isError"]==false,"typed slotted setup failed: {setup}");
        let initial=rna_call(&mut e,"animation.slotted_inspect",json!({}),4);
        let reply=call(&mut e,"anim.version_bone_hide_property",json!({}),5);
        let final_state=rna_call(&mut e,"animation.slotted_inspect",json!({}),6);
        let before=&initial["structuredContent"];let after=&final_state["structuredContent"];
        let (undo,redo)=if before["store"]!=after["store"]{
            let ur=call(&mut e,"ed.undo",json!({"editor":"SLOTTED_ACTION"}),7);
            let u=rna_call(&mut e,"animation.slotted_inspect",json!({}),8);
            let rr=call(&mut e,"ed.redo",json!({"editor":"SLOTTED_ACTION"}),9);
            let r=rna_call(&mut e,"animation.slotted_inspect",json!({}),10);
            (ur["isError"]==false&&u["structuredContent"]["store"]==before["store"],
             rr["isError"]==false&&r["structuredContent"]["store"]==after["store"])
        }else{(before["undo_depth"]==after["undo_depth"],before["redo_depth"]==after["redo_depth"])};
        let second=call(&mut e,"anim.version_bone_hide_property",json!({}),11);
        let second_read=rna_call(&mut e,"animation.slotted_inspect",json!({}),12);
        let descriptor=e.call_tool("operator.describe",&json!({"idname":"anim.version_bone_hide_property"})).unwrap();
        result.push(json!({"id":x["id"],"reply":reply,"initial":before["store"]["actions"],"final":after["store"]["actions"],
            "second":second,"second_store":second_read["structuredContent"]["store"]["actions"],
            "second_unchanged":second_read["structuredContent"]["store"]==after["store"]&&second_read["structuredContent"]["undo_depth"]==after["undo_depth"],
            "undo":undo,"redo":redo,"description":descriptor}));
    }
    result
}


fn movie_snap(e:&mut AetherEngine)->Value{
    let ret=rna_call(e,"sequencer.movie_info",json!({}),101);
    assert!(ret["isError"]==false,"movie info {ret}");
    ret["structuredContent"].clone()
}
fn movie_rows(v:&Value)->Value{
    json!(v["strips"].as_array().unwrap().iter().map(|s|{
        let mut row=json!({"name":s["name"],"kind":s["kind"],"channel":s["channel"],"frame_start":s["frame_start"],
            "frame_end":s["frame_end"],"selected":s["selected"],"use_deinterlace":s["use_deinterlace"]});
        if let Some(m)=s.get("movie"){
            row["movie"]=json!({"width":m["width"],"height":m["height"],"fps":m["fps"],"source_frames":m["source_frames"]});
        }row
    }).collect::<Vec<_>>())
}
fn movie_frames(e:&mut AetherEngine,n:u64)->Value{
    json!((1..=n).map(|frame|{
        let r=rna_call(e,"sequencer.movie_frame",json!({"strip":"Pattern","timeline_frame":frame}),100+frame as u32);
        assert!(r["isError"]==false,"movie read {r}");
        r["structuredContent"]["rgb_hex"].clone()
    }).collect::<Vec<_>>())
}
fn movie_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        for (name,channel) in [("Second",3),("Pattern",1)]{
            let reply=call(&mut e,"sequencer.movie_strip_add",json!({"name":name,"filepath":x["filepath"],"frame_start":1,
                "channel":channel,"sound":false,"adjust_playback_rate":false,"move_strips":false}),1);
            assert!(reply["isError"]==false,"native movie add: {reply}");
        }
        let count=x["frames"].as_u64().unwrap();
        let reply=call(&mut e,"sequencer.effect_strip_add",json!({"name":"Color","type":"COLOR","channel":2,
            "frame_start":1,"length":count}),2);
        assert!(reply["isError"]==false,"simple fixture effect strip: {reply}");
        if x["selection"]=="ALL"||x["selection"]=="NONE"{
            let action=if x["selection"]=="ALL"{"SELECT"}else{"DESELECT"};
            let reply=call(&mut e,"sequencer.select_all",json!({"action":action}),3);assert!(reply["isError"]==false);
        }
        let before=movie_snap(&mut e);let original=movie_frames(&mut e,count);
        let reply=call(&mut e,"sequencer.deinterlace_selected_movies",json!({}),4);
        let after=movie_snap(&mut e);let filtered=movie_frames(&mut e,count);
        let second=call(&mut e,"sequencer.deinterlace_selected_movies",json!({}),5);
        let second_unchanged=after==movie_snap(&mut e);
        let (undo,redo)=if movie_rows(&before)!=movie_rows(&after){
            let ur=call(&mut e,"ed.undo",json!({"editor":"SEQUENCER"}),6);
            let u=ur["isError"]==false&&movie_rows(&movie_snap(&mut e))==movie_rows(&before)&&movie_frames(&mut e,count)==original;
            let rr=call(&mut e,"ed.redo",json!({"editor":"SEQUENCER"}),7);
            (u,rr["isError"]==false&&movie_rows(&movie_snap(&mut e))==movie_rows(&after)&&movie_frames(&mut e,count)==filtered)
        }else{(before["undo_depth"]==after["undo_depth"],before["redo_depth"]==after["redo_depth"])};
        let description=e.call_tool("operator.describe",&json!({"idname":"sequencer.deinterlace_selected_movies"})).unwrap();
        let add_description=e.call_tool("operator.describe",&json!({"idname":"sequencer.movie_strip_add"})).unwrap();
        result.push(json!({"id":x["id"],"initial":movie_rows(&before),"final":movie_rows(&after),"original":original,"filtered":filtered,
            "reply":reply,"second":second,"second_unchanged":second_unchanged,"undo":undo,"redo":redo,
            "description":description,"add_description":add_description}));
    }
    result
}


fn socket_state(e:&mut AetherEngine)->Value{
    let response=rna_call(e,"node.socket_graph_inspect",json!({"tree":"Fixture"}),101);
    assert!(response["isError"]==false,"socket graph inspect failed: {response}");
    response["structuredContent"].clone()
}
fn socket_view(v:&Value)->Value{
    let c=&v["collections"][0];let mut links=Vec::new();
    for n in v["graph"]["nodes"].as_array().unwrap(){
        for (port,b) in n["sockets"].as_object().unwrap(){
            if b["source"]=="link"{
                links.push(json!([b["value"]["node"],b["value"]["port"],n["id"],port]));
            }
        }
    }
    links.sort_by_key(|v|v.to_string());
    json!({"items":c["items"]["items"],"active_index":c["active_index"],"active":c["items"]["active"],
        "ordered_ports":c["ordered_ports"],"links":links})
}
fn socket_move_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let reply=rna_call(&mut e,"node.socket_graph_configure",json!({"tree":"Fixture","editor_graph":x["editor_graph"]}),1);
        assert!(reply["isError"]==false,"socket graph setup: {reply}");
        let before=socket_state(&mut e);let op=x["id"].as_str().unwrap();
        let invalid=call(&mut e,op,json!({"tree":"Fixture","node_id":"absent","direction":"UP"}),2);
        assert!(invalid["isError"]==true&&socket_state(&mut e)==before);
        let up=call(&mut e,op,json!({"tree":"Fixture","direction":"UP"}),3);
        assert!(up["isError"]==false&&up["structuredContent"]["status"]=="FINISHED"&&up["structuredContent"]["changed"]==true,"socket up {up}");
        let after=socket_state(&mut e);
        let ur=call(&mut e,"ed.undo",json!({"editor":"SOCKET_ITEMS","tree":"Fixture"}),4);
        let u=socket_state(&mut e);let undo=ur["isError"]==false&&socket_view(&u)==socket_view(&before)&&u["graph"]==before["graph"];
        let rr=call(&mut e,"ed.redo",json!({"editor":"SOCKET_ITEMS","tree":"Fixture"}),5);
        let r=socket_state(&mut e);let redo=rr["isError"]==false&&socket_view(&r)==socket_view(&after)&&r["graph"]==after["graph"];
        let down=call(&mut e,op,json!({"tree":"Fixture","direction":"DOWN"}),6);
        assert!(down["isError"]==false&&down["structuredContent"]["status"]=="FINISHED"&&down["structuredContent"]["changed"]==true,"socket down {down}");
        let restored=socket_state(&mut e);
        let edge=call(&mut e,op,json!({"tree":"Fixture","direction":"DOWN"}),7);
        let boundary=socket_state(&mut e);
        let boundary_unchanged=edge["isError"]==false&&edge["structuredContent"]["status"]=="FINISHED"&&edge["structuredContent"]["changed"]==false&&restored==boundary;
        let graph_preserved=[&after,&restored,&boundary].iter().all(|v|v["graph"]==before["graph"]&&v["input_types"]==before["input_types"]&&v["pairs"]==before["pairs"]);
        let description=e.call_tool("operator.describe",&json!({"idname":op})).unwrap();
        result.push(json!({"id":x["id"],"initial":socket_view(&before),"after":socket_view(&after),"restored":socket_view(&restored),"boundary":socket_view(&boundary),
            "undo":undo,"redo":redo,"boundary_unchanged":boundary_unchanged,"graph_preserved":graph_preserved,"description":description,
            "up":up,"down":down,"boundary_reply":edge}));
    }
    result
}


fn geom_state(e:&AetherEngine,id:aether_core::ObjectId)->Value{
    let m=&e.scene.objects[&id].source_mesh;
    let selection=e.scene.edit_selections.get(&id);
    let vv=selection.map(|s|s.verts.iter().map(|&v|m.vertices[v as usize]).collect::<Vec<_>>()).unwrap_or_default();
    let ee=selection.map(|s|s.edges.iter().map(|&i|m.edges[i as usize].map(|v|m.vertices[v as usize])).collect::<Vec<_>>()).unwrap_or_default();
    json!({"p":m.vertices,"f":m.faces.iter().map(|f|f.vertices.clone()).collect::<Vec<_>>(),"selected_vertices":vv,"selected_edges":ee})
}
fn checked_geom_cases(fs:&[Value])->Vec<Value>{
    let mut result=Vec::new();
    for x in fs{
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let kind=x["kind"].as_str().unwrap();
        let p:Vec<[f64;3]>=serde_json::from_value(x["source"]["p"].clone()).unwrap();
        let raw:Vec<Vec<u32>>=serde_json::from_value(x["source"]["f"].clone()).unwrap();
        let faces=raw.into_iter().map(|vertices|aether_geometry::Face{vertices,material_index:0,smooth:kind=="detail"}).collect();
        let oid=e.scene.add_object("Grid",aether_geometry::Mesh::new("Grid",p,faces),Default::default());
        let mut setup=x.get("setup").cloned().unwrap_or_else(||json!({}));setup["object"]=json!("Grid");
        let mut mode_gate=true;
        if kind=="mask"{
            let r=rna_call(&mut e,"sculpt.mask_context_set",setup,1);assert!(r["isError"]==false,"mask setup {r}");
            let r=call(&mut e,"sculpt.sculptmode_toggle",json!({"object":"Grid"}),2);assert!(r["isError"]==false,"sculpt mode {r}");mode_gate&=r["structuredContent"]["sculpt_mode"]==true;
        }else if kind=="detail"{
            let r=call(&mut e,"sculpt.sculptmode_toggle",json!({"object":"Grid"}),1);assert!(r["isError"]==false,"sculpt mode {r}");mode_gate&=r["structuredContent"]["sculpt_mode"]==true;
            let r=call(&mut e,"sculpt.dynamic_topology_toggle",json!({"object":"Grid"}),2);assert!(r["isError"]==false,"native dyntopo context {r}");
        }else{
            let r=rna_call(&mut e,"mesh.edit_context_set",setup,1);assert!(r["isError"]==false,"mesh edit setup {r}");
        }
        let before=serde_json::to_value(&e.scene).unwrap();
        let initial=geom_state(&e,oid);
        let mut p=x["params"].clone();p["object"]=json!("Grid");
        let start=std::time::Instant::now();
        let response=call(&mut e,x["op"].as_str().unwrap(),p,3);
        let sec=start.elapsed().as_secs_f64();
        let after=serde_json::to_value(&e.scene).unwrap();
        let final_state=geom_state(&e,oid);
        let mask_state=if kind=="modal"{json!(null)}else{
            rna_call(&mut e,"sculpt.mask_inspect",json!({"object":"Grid"}),4)["structuredContent"].clone()
        };
        let (undo,redo)=if before!=after&&response["isError"]==false{
            let ur=rna_call(&mut e,"transaction.undo",json!({}),5);
            let u=ur["isError"]==false&&before==serde_json::to_value(&e.scene).unwrap();
            let rr=rna_call(&mut e,"transaction.redo",json!({}),6);
            (u,rr["isError"]==false&&after==serde_json::to_value(&e.scene).unwrap())
        }else{(before==after,before==after)};
        if kind!="modal"{
            let exit=call(&mut e,"sculpt.sculptmode_toggle",json!({"object":"Grid"}),7);
            mode_gate&=exit["isError"]==false&&exit["structuredContent"]["sculpt_mode"]==false&&exit["structuredContent"]["dyntopo"]==false;
        }
        result.push(json!({"id":x["id"],"initial":initial,"final":final_state,"mask_state":mask_state,
            "reply":response,"seconds":sec,"undo":undo,"redo":redo,"mode_gate":mode_gate}));
    }
    result
}


fn clip_media_case(x:&Value)->Value{
    use std::{fs,io::Write,time::{SystemTime,UNIX_EPOCH}};
    // Only the explicit test harness writes authored synthetic fixture bytes.
    // It creates its own directory/file; no caller-provided path is writable.
    let root=std::env::current_dir().unwrap().canonicalize().unwrap();
    let testing=root.join("tests").canonicalize().unwrap();
    assert!(testing.starts_with(&root));
    let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir=testing.join(format!("w2_clip_media_native_{}_{}",std::process::id(),now));
    fs::create_dir(&dir).unwrap();
    let path=dir.join("Clip.avi");
    let bytes=|key:&str|{
        let v:Vec<u8>=serde_json::from_value(x[key].clone()).unwrap();
        assert!(!v.is_empty()&&v.len()<=1024*1024);v
    };
    let a=bytes("first");let b=bytes("replacement");
    let mut owned=fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
    owned.write_all(&a).unwrap();owned.sync_all().unwrap();drop(owned);
    let rel=dir.strip_prefix(&root).unwrap().to_str().unwrap();
    let mut e=AetherEngine::new(&root);
    let p=json!({"directory":rel,"files":[{"name":"Clip.avi"}],"relative_path":false});
    let info=|e:&mut AetherEngine|{
        let r=rna_call(e,"clip.media_info",json!({}),7);assert_eq!(r["isError"],false,"{r}");
        r["structuredContent"].clone()
    };
    let frames=|e:&mut AetherEngine,n:u64|{
        (1..=n).map(|i|{
            let r=rna_call(e,"clip.media_frame",json!({"clip_frame":i}),8);
            assert_eq!(r["isError"],false,"{r}");
            r["structuredContent"]["rgb_hex"].clone()
        }).collect::<Vec<_>>()
    };
    let model=|v:&Value|json!({"name":v["name"],"size":v["size"],"frame_duration":v["frame_duration"],
        "fps":v["fps"],"frame_start":v["frame_start"],"tracks":v["tracks"]});
    let initial=serde_json::to_value(&e.w149.clip).unwrap();
    let opened=call(&mut e,"clip.open",p.clone(),1);
    let first=info(&mut e);let rgb_a=frames(&mut e,first["frame_duration"].as_u64().unwrap());
    let undo_open=call(&mut e,"ed.undo",json!({"editor":"CLIP"}),2);
    let unopen=undo_open["isError"]==false&&e.w149.clip.w2_media.is_none()&&initial==serde_json::to_value(&e.w149.clip).unwrap();
    let redo_open=call(&mut e,"ed.redo",json!({"editor":"CLIP"}),3);
    let re_open=redo_open["isError"]==false&&first==info(&mut e);
    assert_eq!(call(&mut e,"clip.add_marker",json!({"name":"Tracking","frame":1,"location":[0.25,0.5]}),4)["isError"],false);
    let tracked=info(&mut e);
    let reopen=call(&mut e,"clip.open",p.clone(),5);
    let reopen_state=info(&mut e);
    let no_reopen=reopen["isError"]==false&&reopen["structuredContent"]["changed"]==false&&tracked==reopen_state;
    // Replace bytes of our freshly created local fixture, preserving source identity.
    fs::write(&path,&b).unwrap();
    let reload=call(&mut e,"clip.reload",json!({}),6);
    let loaded=info(&mut e);let rgb_b=frames(&mut e,loaded["frame_duration"].as_u64().unwrap());
    let no_change_file=fs::read(&path).unwrap()==b;
    fs::write(&path,&b[..b.len()-1]).unwrap();
    let bad_reload=call(&mut e,"clip.reload",json!({}),9);
    let bad_gate=bad_reload["isError"]==true&&loaded==info(&mut e);
    fs::write(&path,&b).unwrap();
    let undo_reload=call(&mut e,"ed.undo",json!({"editor":"CLIP"}),10);
    let undo_state=info(&mut e);
    let undo_gate=undo_reload["isError"]==false&&model(&undo_state)==model(&tracked)&&
        frames(&mut e,3)==rgb_a&&fs::read(&path).unwrap()==b;
    let redo_reload=call(&mut e,"ed.redo",json!({"editor":"CLIP"}),11);
    let redo_state=info(&mut e);
    let redo_gate=redo_reload["isError"]==false&&loaded==redo_state&&frames(&mut e,5)==rgb_b&&fs::read(&path).unwrap()==b;
    let describe=|e:&mut AetherEngine,id:&str| e.call_tool("operator.describe",&json!({"idname":id})).unwrap();
    let d_open=describe(&mut e,"clip.open");let d_reload=describe(&mut e,"clip.reload");
    let mut negatives=Vec::new();
    for q in [json!({"directory":rel,"files":[{"name":"../Clip.avi"}]}),
        json!({"directory":"../","files":[{"name":"Clip.avi"}]}),
        json!({"directory":rel,"files":[]}),
        json!({"directory":rel,"files":[{"name":"Clip.avi"},{"name":"Clip.avi"}]})]{
        let r=call(&mut e,"clip.open",q,12);
        negatives.push(r["isError"]==true&&info(&mut e)==loaded);
    }
    let out=json!({"opened":opened,"first":model(&first),"tracked":model(&tracked),
        "reopen":reopen,"reopen_state":model(&reopen_state),"reload":reload,"after":model(&loaded),
        "first_frames":rgb_a,"reload_frames":rgb_b,"undo_open":unopen,"redo_open":re_open,
        "reopen_unchanged":no_reopen,"reload_invalid_atomic":bad_gate,"bad_reload":bad_reload,
        "undo_reload":undo_gate,"redo_reload":redo_gate,"disk_unchanged":no_change_file,
        "negatives":negatives,"open_description":d_open,"reload_description":d_reload});
    drop(e);fs::remove_file(&path).unwrap();fs::remove_dir(&dir).unwrap();
    out
}

fn main(){
    let mut input=String::new();io::stdin().read_to_string(&mut input).unwrap();
    let request:Value=serde_json::from_str(&input).unwrap();
    if let Some(f)=request.get("clip_media_fixture"){
        println!("{}",clip_media_case(f));return
    }
    if let Some(gate)=request.get("clip_media_negative"){
        let mut e=AetherEngine::new(std::path::PathBuf::from(gate["fixture_root"].as_str().unwrap()));
        let before=serde_json::to_value(&e.w149.clip).unwrap();
        let reply=call(&mut e,"clip.open",gate["params"].clone(),1);
        let after=serde_json::to_value(&e.w149.clip).unwrap();
        println!("{}",json!({"reply":reply,"unchanged":before==after&&e.w149.clip.w2_media.is_none()}));return
    }
    if let Some(fs)=request.get("checked_geom_fixtures").and_then(Value::as_array){
        println!("{}",json!(checked_geom_cases(fs)));return
    }
    if let Some(ids)=request.get("operator_audit").and_then(Value::as_array){
        assert!(ids.len()<=3000);let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let rows:Vec<_>=ids.iter().enumerate().map(|(i,id)|{
            let reply=rna_call(&mut e,"operator.describe",json!({"idname":id}),i as u32+1);
            json!({"id":id,"reply":reply})
        }).collect();println!("{}",json!(rows));return
    }
    if let Some(fs)=request.get("socket_move_fixtures").and_then(Value::as_array){
        println!("{}",json!(socket_move_cases(fs)));return
    }
    if let Some(gate)=request.get("movie_negative"){
        let mut e=AetherEngine::new(std::path::PathBuf::from(gate["fixture_root"].as_str().unwrap()));
        let before=movie_snap(&mut e);
        let reply=call(&mut e,"sequencer.movie_strip_add",gate["params"].clone(),1);
        let after=movie_snap(&mut e);
        println!("{}",json!({"reply":reply,"unchanged":before==after}));return
    }
    if let Some(fs)=request.get("movie_fixtures").and_then(Value::as_array){
        println!("{}",json!(movie_cases(fs)));return
    }
    if let Some(fs)=request.get("constraint_mcp").and_then(Value::as_array){
        println!("{}",json!(track_cases(fs)));return
    }
    if request.get("constraint_add_gap").and_then(Value::as_bool)==Some(true){
        let mut e=AetherEngine::new(std::env::current_dir().unwrap());
        let create=call(&mut e,"mesh.primitive_cube_add",json!({"name":"Owner","location":[0.2,-0.4,0.7]}),1);
        assert_eq!(create["isError"],false);
        let before=serde_json::to_value(&e.scene).unwrap();
        let reply=call(&mut e,"object.constraint_add",json!({"type":"COPY_LOCATION","object":"Owner"}),2);
        let legacy=call(&mut e,"object.constraint_add",json!({"kind":"COPY_LOCATION","target_location":[1,2,3],"object":"Owner"}),3);
        let unknown=rna_call(&mut e,"rig.apply_constraint",json!({"object":"Owner","kind":"DOES_NOT_EXIST","height_z":100}),4);
        let absent=rna_call(&mut e,"rig.apply_constraint",json!({"object":"Owner","height_z":100}),5);
        let unchanged=before==serde_json::to_value(&e.scene).unwrap();
        let describe=e.call_tool("operator.describe",&json!({"idname":"object.constraint_add"})).unwrap();
        println!("{}",json!({"reply":reply,"legacy":legacy,"unknown":unknown,"absent":absent,"unchanged":unchanged,"description":describe}));return
    }
    if let Some(fs)=request.get("track_mcp").and_then(Value::as_array){
        println!("{}",json!(track_cases(fs)));return
    }
    if let Some(fs)=request.get("slot_fixtures").and_then(Value::as_array){
        println!("{}",json!(slotted_cases(fs)));return
    }
    if let Some(fs)=request.get("gp_fixtures").and_then(Value::as_array){
        println!("{}",json!(gp_cases(fs)));return
    }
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


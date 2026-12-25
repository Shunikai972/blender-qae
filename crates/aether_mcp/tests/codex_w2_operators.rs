use aether_mcp::AetherEngine;
use aether_sequencer::{Strip,StripKind};
use serde_json::{json,Value};
use std::collections::BTreeSet;

fn fixture()->AetherEngine{
    let mut e=AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    for (name,ch,start) in [("A",1,1),("B",2,30)]{
        e.sequencer.add_strip(Strip{name:name.into(),kind:StripKind::Color,channel:ch,frame_start:start,frame_duration:10,
            opacity:0.625,source_ref:"color:0.25,0.5,0.75".into(),muted:false,locked:false});
    }
    e.w143.seq.selected_strips=BTreeSet::from(["A".into()]);
    e
}
fn op(e:&mut AetherEngine,id:&str,p:Value)->Result<Value,aether_core::AetherError>{
    e.call_tool("operator.execute",&json!({"idname":id,"params":p}))
}
fn params(d:[i32;2])->Value{json!({"TRANSFORM_OT_seq_slide":{"value":d}})}

#[test]
fn duplicate_move_preserves_original_and_selection_undo_redo(){
    let mut e=fixture();let t=e.sequencer.clone();
    let before=e.w143.seq.selected_strips.clone();
    assert_eq!(op(&mut e,"sequencer.duplicate_move",params([12,1])).unwrap()["copies"]["A"],"A.001");
    let new=e.sequencer.clone();assert_eq!(new.strips.len(),3);
    assert_eq!(new.strips[0],t.strips[0]);
    assert_eq!(new.strips[2].frame_start,13);assert_eq!(new.strips[2].channel,2);
    assert_eq!(new.strips[2].source_ref,t.strips[0].source_ref);
    assert_eq!(e.w163.selected_strips,BTreeSet::from(["A.001".into()]));
    op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).unwrap();
    assert_eq!(e.sequencer,t);assert_eq!(e.w143.seq.selected_strips,before);
    op(&mut e,"ed.redo",json!({"editor":"SEQUENCER"})).unwrap();
    assert_eq!(e.sequencer,new);assert_eq!(e.w143.seq.selected_strips,BTreeSet::from(["A.001".into()]));
}
#[test]
fn invalid_overlap_unsupported_type_and_stale_selection_refuse_atomically(){
    let mut e=fixture();let t=e.sequencer.clone();
    for p in [params([0,0]),params([1,-1]),json!({}),json!({"strips":["Missing"],"TRANSFORM_OT_seq_slide":{"value":[20,0]}})]{
        assert!(op(&mut e,"sequencer.duplicate_move",p).is_err());assert_eq!(e.sequencer,t);
    }
    assert!(op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).is_err());
    e.sequencer.strips[0].kind=StripKind::Audio;let t=e.sequencer.clone();
    assert!(op(&mut e,"sequencer.duplicate_move_linked",params([12,1])).is_err());
    assert_eq!(e.sequencer,t);
}
#[test]
fn hidden_advanced_metadata_and_unrelated_mutation_block_false_undo(){
    let mut e=fixture();let t=e.sequencer.clone();
    e.w143.seq.retiming_keys.insert("A".into(),vec![1,3]);
    assert!(op(&mut e,"sequencer.duplicate_move",params([12,1])).is_err());assert_eq!(e.sequencer,t);
    e.w143.seq.retiming_keys.clear();
    op(&mut e,"sequencer.duplicate_move",params([12,1])).unwrap();
    e.sequencer.strips[0].frame_start+=1;let after=e.sequencer.clone();
    assert!(op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).is_err());
    assert_eq!(e.sequencer,after);
}


fn rna_fixture()->AetherEngine {
    let mut e=fixture();
    e.scene.add_object("RNAFixture",aether_geometry::Mesh::create_box("RNAFixture",[2.,2.,2.]),Default::default());
    e.scene.add_modifier("RNAFixture","Bevel",aether_modifiers::ModifierSpec::Bevel{
        width:0.1,segments:1,affect:"EDGES".into()
    }).unwrap();
    e
}
#[test]
fn actual_bound_rna_transforms_and_batches_are_atomic_undoable(){
    let mut e=rna_fixture();
    let t=json!({"type":"OBJECT","object":"RNAFixture"});
    let args=json!({"target":t,"writes":[{"property":"location","value":[1.25,2.,-3.]},{"property":"scale","value":[2.,0.5,-1.]}]});
    let result=e.call_tool("rna.bound_set_batch",&args).unwrap();
    assert_eq!(result["values"]["location"],json!([1.25,2.,-3.]));
    assert_eq!(result["updates"][0]["recalc"],json!(["TRANSFORM"]));
    assert_eq!(e.scene.find_by_name("RNAFixture").unwrap().transform.scale,[2.,0.5,-1.]);
    let rev=e.scene.revision;
    assert!(e.call_tool("rna.bound_set_batch",&json!({"target":t,"writes":[{"property":"location","value":[9.,9.,9.]},{"property":"rotation_euler","value":[1.,2.]}]})).is_err());
    assert_eq!(e.scene.revision,rev);assert_eq!(e.scene.find_by_name("RNAFixture").unwrap().transform.location,[1.25,2.,-3.]);
    e.call_tool("transaction.undo",&json!({})).unwrap();
    assert_eq!(e.scene.find_by_name("RNAFixture").unwrap().transform.location,[0.;3]);
    e.call_tool("transaction.redo",&json!({})).unwrap();
    assert_eq!(e.scene.find_by_name("RNAFixture").unwrap().transform.location,[1.25,2.,-3.]);
}
#[test]
fn bound_bevel_honors_rna_ranges_and_explicit_targets(){
    let mut e=rna_fixture();
    let target=json!({"type":"BEVEL_MODIFIER","object":"RNAFixture","modifier":"Bevel"});
    let r=e.call_tool("rna.bound_set_batch",&json!({"target":target,"writes":[{"property":"width","value":-1.0},{"property":"segments","value":2000}]})).unwrap();
    assert_eq!(r["values"]["width"],0.);
    assert_eq!(r["values"]["segments"],1000);
    assert_eq!(r["updates"][1]["recalc"],json!(["GEOMETRY"]));
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("rna.bound_set_batch",&json!({"target":target,"writes":[{"property":"width","value":0.3},{"property":"name","value":"Other"}]})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    assert!(e.call_tool("rna.bound_get",&json!({"target":{"type":"OBJECT","object":"Missing"},"properties":["location"]})).is_err());
}
#[test]
fn frame_current_preserves_subframe_and_outer_transaction(){
    let mut e=rna_fixture();e.scene.frame=9.25;
    e.call_tool("transaction.begin",&json!({"label":"outer"})).unwrap();
    let r=e.call_tool("rna.bound_set_batch",&json!({"target":{"type":"SCENE"},"writes":[{"property":"frame_current","value":21}]})).unwrap();
    assert_eq!(r["outer_transaction"],true);assert_eq!(e.scene.frame,21.25);assert_eq!(r["values"]["frame_current"],21);
    e.call_tool("transaction.rollback",&json!({})).unwrap();
    assert_eq!(e.scene.frame,9.25);
}

#[test]
fn object_select_hide_and_reveal_mutate_real_editor_state_with_cancel(){
    let mut e=fixture();
    for n in ["A","B","C"]{e.scene.add_object(n,aether_geometry::Mesh::new(n,vec![],vec![]),Default::default());}
    e.w142.hidden_objects.insert("C".into());
    let r=op(&mut e,"object.select_all",json!({"action":"SELECT"})).unwrap();
    assert_eq!(r["status"],"FINISHED");assert_eq!(e.w152.selected_objects,BTreeSet::from(["A".into(),"B".into()]));
    assert_eq!(e.w149.outliner.selected_objects,e.w152.selected_objects);
    assert_eq!(op(&mut e,"object.select_all",json!({"action":"SELECT"})).unwrap()["status"],"CANCELLED");
    op(&mut e,"object.hide_view_set",json!({"unselected":false})).unwrap();
    assert!(e.w152.selected_objects.is_empty());assert_eq!(e.w142.hidden_objects.len(),3);
    op(&mut e,"ed.undo",json!({"editor":"OBJECT"})).unwrap();assert_eq!(e.w142.hidden_objects,BTreeSet::from(["C".into()]));
    op(&mut e,"ed.redo",json!({"editor":"OBJECT"})).unwrap();assert_eq!(e.w142.hidden_objects.len(),3);
    op(&mut e,"object.hide_view_clear",json!({"select":false})).unwrap();
    assert!(e.w142.hidden_objects.is_empty()&&e.w152.selected_objects.is_empty());
    assert_eq!(op(&mut e,"object.hide_view_clear",json!({})).unwrap()["status"],"CANCELLED");
}
#[test]
fn object_selection_respects_collections_and_refuses_wrong_mode(){
    let mut e=fixture();
    for (n,c) in [("A","Main"),("B","Hidden")]{
        e.scene.add_object(n,aether_geometry::Mesh::new(n,vec![],vec![]),Default::default());
        e.scene.find_by_name_mut(n).unwrap().collection=c.into();
    }
    e.w149.outliner.hidden_collections.insert("Hidden".into());
    op(&mut e,"object.select_all",json!({"action":"SELECT"})).unwrap();
    assert_eq!(e.w152.selected_objects,BTreeSet::from(["A".into()]));
    e.w142.object_mode="EDIT".into();
    assert!(op(&mut e,"object.hide_view_set",json!({})).is_err());
    assert!(e.w142.hidden_objects.is_empty());
}
#[test]
fn node_selection_is_per_tree_and_stale_undo_refused(){
    let mut e=fixture();
    for tree in ["T","Other"]{
        let mut nt=aether_nodes::NodeTree::new(tree,"ShaderNodeTree");
        for name in ["N1","N2"]{nt.add_node(name,name,aether_nodes::NodeKind::ValueFloat{value:1.0});}
        e.node_trees.insert(tree.into(),nt);
    }
    op(&mut e,"node.select_all",json!({"tree":"T","action":"SELECT"})).unwrap();
    assert_eq!(e.w152.w2_selected_nodes["T"],BTreeSet::from(["N1".into(),"N2".into()]));
    assert!(e.w152.w2_selected_nodes.get("Other").is_none());
    op(&mut e,"ed.undo",json!({"editor":"NODE"})).unwrap();assert!(e.w152.w2_selected_nodes.is_empty());
    op(&mut e,"ed.redo",json!({"editor":"NODE"})).unwrap();
    e.node_trees.get_mut("T").unwrap().add_node("New","New",aether_nodes::NodeKind::ValueFloat{value:2.});
    assert!(op(&mut e,"ed.undo",json!({"editor":"NODE"})).is_err());
    assert_eq!(e.w152.w2_selected_nodes["T"].len(),2);
}
#[test]
fn sequencer_handle_selection_and_select_all_are_actual_state(){
    let mut e=fixture();
    e.sequencer.strips[1].frame_start=11;e.sequencer.strips[1].channel=1;
    op(&mut e,"sequencer.select_handles",json!({"side":"RIGHT_NEIGHBOR"})).unwrap();
    assert_eq!(e.w143.seq.selected_strips,BTreeSet::from(["A".into(),"B".into()]));
    assert_eq!(e.w143.seq.selected_left_handles,BTreeSet::from(["B".into()]));
    op(&mut e,"sequencer.select_all",json!({"action":"INVERT"})).unwrap();
    assert!(e.w143.seq.selected_strips.is_empty()&&e.w143.seq.selected_left_handles.is_empty());
    op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).unwrap();
    assert_eq!(e.w143.seq.selected_left_handles,BTreeSet::from(["B".into()]));
}
#[test]
fn clip_copy_settings_preserves_positions_and_rejects_missing_context(){
    let mut e=fixture();
    assert!(op(&mut e,"clip.track_settings_to_track",json!({})).is_err());
    let settings=json!({"correlation_min":0.5,"frames_limit":10,"pattern_match":"KEYFRAME","margin":5,
        "motion_model":"Affine","use_brute":false,"use_normalization":true,"use_mask":false,"use_red_channel":true,
        "use_green_channel":true,"use_blue_channel":true,"weight":0.5});
    let win=json!({"pattern_corners":[[-0.125,-0.125],[0.125,-0.125],[0.125,0.125],[-0.125,0.125]],
        "search_min":[-0.25,-0.25],"search_max":[0.25,0.25]});
    op(&mut e,"clip.add_marker",json!({"name":"Source","frame":1,"location":[0.25,0.5],"track_settings":settings,"marker_window":win})).unwrap();
    op(&mut e,"clip.add_marker",json!({"name":"Dest","frame":1,"location":[0.75,0.5]})).unwrap();
    let before=e.w149.clip.tracks.clone();
    op(&mut e,"clip.track_settings_to_track",json!({"active_track":"Source","frame":1})).unwrap();
    let dest=&e.w149.clip.tracks[1];
    assert_eq!(dest.markers,before[1].markers);
    assert_eq!(dest.w2_settings,before[0].w2_settings);
    assert_eq!(dest.w2_marker_windows,before[0].w2_marker_windows);
    op(&mut e,"ed.undo",json!({"editor":"CLIP"})).unwrap();assert_eq!(e.w149.clip.tracks,before);
    op(&mut e,"ed.redo",json!({"editor":"CLIP"})).unwrap();assert!(e.w149.clip.tracks[1].w2_settings.is_some());
    let after=e.w149.clip.tracks.clone();
    assert!(op(&mut e,"clip.track_settings_to_track",json!({"active_track":"Absent","frame":1})).is_err());assert_eq!(e.w149.clip.tracks,after);
}

#[test]
fn frame_mcp_is_request_local_parent_aware_and_fail_closed(){
    let mut e=fixture();
    let mesh=aether_geometry::Mesh::create_box("ParentTest",[2.,2.,2.]);
    let p=e.scene.add_object("Parent",mesh.clone(),aether_math::Transform{location:[2.,0.,0.],..Default::default()});
    let c=e.scene.add_object("Child",mesh.clone(),aether_math::Transform{location:[1.,0.,0.],..Default::default()});
    e.scene.set_parent(c,Some(p)).unwrap();
    let before=serde_json::to_value(&e.scene).unwrap();
    let mut tracks=serde_json::Map::new();tracks.insert(p.0.to_string(),json!([
        {"frame":1.0,"transform":{"location":[2.,0.,0.],"rotation_euler":[0.,0.,0.],"scale":[1.,1.,1.]}},
        {"frame":11.0,"transform":{"location":[6.,0.,0.],"rotation_euler":[0.,0.,0.],"scale":[1.,1.,1.]}}
    ]));
    let r=e.call_tool("scene.evaluate_frame",&json!({"frame":6.0,"options":{"tracks":tracks}})).unwrap();
    assert_eq!(r["cache_scope"],"request_local");
    let child=r["objects"].as_array().unwrap().iter().find(|o|o["name"]=="Child").unwrap();
    assert_eq!(child["matrix"][0][3],5.0);
    assert_eq!(child["world_bounds"]["min"][0],4.0);
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    assert!(e.call_tool("scene.evaluate_frame",&json!({"frame":6,"options":{"tracks":{"99999999":[]}}})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    let r=e.call_tool("scene.inspect",&json!({})).unwrap();
    let child=r["data"]["objects"].as_array().unwrap().iter().find(|o|o["name"]=="Child").unwrap();
    assert_eq!(child["world_location_m"][0],3.0);
}
#[test]
fn parent_aware_goal_clearance_rejects_bad_range_and_uses_actual_world_geometry(){
    let mut e=fixture();
    let mesh=aether_geometry::Mesh::create_box("Cube",[2.,2.,2.]);
    let p=e.scene.add_object("P",mesh.clone(),aether_math::Transform{location:[10.,0.,0.],..Default::default()});
    let c=e.scene.add_object("Movable",mesh.clone(),Default::default());
    e.scene.add_object("Fixed",mesh,Default::default());e.scene.set_parent(c,Some(p)).unwrap();
    let r=e.call_tool("goal.solve_clearance",&json!({"movable":"Movable","fixed":"Fixed","min_clearance_mm":7000.0,"max_clearance_mm":9000.0})).unwrap();
    assert_eq!(r["status"],"SATISFIED");assert_eq!(r["unintended_intersections"],0);
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("goal.solve_clearance",&json!({"movable":"Movable","fixed":"Fixed","min_clearance_mm":10.,"max_clearance_mm":1.})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
}
#[test]
fn checked_boolean_open_input_fails_without_object_or_scene_mutation(){
    let mut e=fixture();
    let mesh=aether_geometry::Mesh::new("Open",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![
        aether_geometry::Face{vertices:vec![0,1,2],material_index:0,smooth:false}
    ]);
    e.scene.add_object("Open",mesh,Default::default());
    e.scene.add_object("Solid",aether_geometry::Mesh::create_box("Solid",[2.,2.,2.]),Default::default());
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("modifier.boolean",&json!({"object_a":"Open","object_b":"Solid","operation":"UNION"})).is_err());
    assert!(op(&mut e,"mesh.intersect",json!({"object":"Open","other":"Solid"})).is_err());
    assert!(op(&mut e,"mesh.intersect_boolean",json!({"object":"Open","other":"Solid","operation":"UNION"})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
}
#[test]
fn bounded_drop_import_uses_only_workspace_and_rolls_back_bad_batch(){
    use std::{fs,time::{SystemTime,UNIX_EPOCH}};
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let id=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir=root.join(format!("w2_drop_native_{}_{}",std::process::id(),id));
    fs::create_dir(&dir).unwrap();
    let mesh=aether_geometry::Mesh::new("Triangle",vec![[0.,0.,0.],[2.,0.,0.],[0.,1.,0.]],vec![
        aether_geometry::Face{vertices:vec![0,1,2],material_index:0,smooth:false}
    ]);
    fs::write(dir.join("Triangle.stl"),aether_io::export_stl_binary(&mesh)).unwrap();
    fs::write(dir.join("Broken.stl"),b"not an stl").unwrap();
    let mut e=AetherEngine::new(&dir);
    let before=serde_json::to_value(&e.scene).unwrap();
    let drop=|files:Vec<&str>|json!({"directory":".","files":files.into_iter().map(|n|json!({"name":n})).collect::<Vec<_>>()});
    assert!(op(&mut e,"wm.drop_import_file",drop(vec!["Triangle.stl","Broken.stl"])).is_err());
    assert!(op(&mut e,"wm.drop_import_file",drop(vec!["../Triangle.stl"])).is_err());
    assert!(op(&mut e,"wm.drop_import_file",json!({"directory":"..","files":[{"name":"Triangle.stl"}]})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"wm.drop_import_file",drop(vec!["Triangle.stl"])).unwrap();
    let after=serde_json::to_value(&e.scene).unwrap();
    assert_eq!(e.scene.objects.len(),1);assert_eq!(e.w152.selected_objects,BTreeSet::from(["Triangle".into()]));
    op(&mut e,"ed.undo",json!({"editor":"DROP_IMPORT"})).unwrap();assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"ed.redo",json!({"editor":"DROP_IMPORT"})).unwrap();assert_eq!(after,serde_json::to_value(&e.scene).unwrap());
    fs::remove_file(dir.join("Triangle.stl")).unwrap();fs::remove_file(dir.join("Broken.stl")).unwrap();fs::remove_dir(&dir).unwrap();
}

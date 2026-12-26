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

#[test]
fn gp_native_setup_duplicate_and_undo_preserve_actual_strokes_and_noop(){
    let mut e=fixture();
    let mk=|points:Vec<[f64;3]>,mat:u32|{
        let mut s=aether_modifiers::GpStroke::line(points);s.material_index=mat;
        s.radii.fill(0.125);s.opacities.fill(0.5);s.colors.fill([0.25,0.5,0.75,1.]);s.uvs.fill(0.125);s.weights.fill(0.5);
        s
    };
    let a=mk(vec![[0.,0.,0.],[0.,1.,0.]],0);
    let b=mk(vec![[2.,0.,0.],[2.,1.,0.]],1);
    let drawing=json!({"frame":1,"strokes":[&a,&b]});
    let setup=json!({"frame":1,"layer":"Layer","materials":["A","B"],"selected":[0],"drawing":drawing});
    let bad=json!({"frame":1,"layer":"Layer","materials":["A"],"selected":[0],"drawing":drawing});
    let old=serde_json::to_value(&e.w143.gp).unwrap();
    assert!(e.call_tool("gp.drawing_set",&bad).is_err());
    assert_eq!(old,serde_json::to_value(&e.w143.gp).unwrap());
    assert!(op(&mut e,"grease_pencil.duplicate_move",json!({})).is_err());
    e.call_tool("gp.drawing_set",&setup).unwrap();
    let read=|e:&mut AetherEngine| e.call_tool("gp.drawing_inspect",&json!({"frame":1})).unwrap();
    let before=read(&mut e);
    assert_eq!(before["drawing"]["strokes"].as_array().unwrap().len(),2);
    assert!(e.call_tool("gp.drawing_set",&setup).is_err()); // replace:true required
    assert!(op(&mut e,"grease_pencil.duplicate_move",json!({"frame":1,"TRANSFORM_OT_translate":{"value":[1.,2.,3.],"constraint_axis":[true,false,false]}})).is_err());
    assert_eq!(read(&mut e),before);
    op(&mut e,"grease_pencil.duplicate_move",json!({"frame":1,"TRANSFORM_OT_translate":{"value":[1.,2.,3.]}})).unwrap();
    let after=read(&mut e);
    assert_eq!(after["selected"],json!([2]));
    assert_eq!(after["drawing"]["strokes"].as_array().unwrap().len(),3);
    assert_eq!(after["drawing"]["strokes"][2]["points"],json!([[1.,2.,3.],[1.,3.,3.]]));
    for f in ["radii","opacities","colors","uvs","weights","material_index","cyclic"]{
        assert_eq!(after["drawing"]["strokes"][2][f],before["drawing"]["strokes"][0][f]);
    }
    op(&mut e,"ed.undo",json!({"editor":"GREASE_PENCIL"})).unwrap();
    assert_eq!(read(&mut e)["drawing"],before["drawing"]);
    op(&mut e,"ed.redo",json!({"editor":"GREASE_PENCIL"})).unwrap();
    assert_eq!(read(&mut e)["drawing"],after["drawing"]);
    e.call_tool("gp.drawing_set",&json!({"frame":1,"layer":"Layer","materials":["A","B"],"selected":[],"drawing":drawing,"replace":true})).unwrap();
    let none_before=read(&mut e);
    let no_change=op(&mut e,"grease_pencil.duplicate_move",json!({"frame":1,"TRANSFORM_OT_translate":{"value":[1.,2.,3.]}})).unwrap();
    assert_eq!(no_change["changed"],false);assert_eq!(read(&mut e),none_before);
    op(&mut e,"grease_pencil.select_all",json!({"action":"SELECT","frame":1})).unwrap();
    let stale=read(&mut e);
    assert!(op(&mut e,"ed.undo",json!({"editor":"GREASE_PENCIL"})).is_err());
    assert_eq!(read(&mut e),stale);
}

#[test]
fn checked_track_to_mcp_atomic_with_explicit_target_and_invalid_context(){
    let mut e=fixture();
    let m=aether_geometry::Mesh::new("Track",vec![],vec![]);
    let own=e.scene.add_object("Owner",m.clone(),aether_math::Transform{location:[2.,0.,0.],..Default::default()});
    let target=e.scene.add_object("Target",m.clone(),aether_math::Transform{location:[0.,3.,1.],..Default::default()});
    let old=serde_json::to_value(&e.scene).unwrap();
    for p in [
        json!({"object":"Owner","kind":"TRACK_TO"}),
        json!({"object":"Owner","kind":"TRACK_TO","target_object":"Absent"}),
        json!({"object":"Owner","kind":"TRACK_TO","target_object":"Owner"}),
        json!({"object":"Owner","kind":"TRACK_TO","target_object":"Target","influence":1.5}),
        json!({"object":"Owner","kind":"TRACK_TO","target_location":[0.,1.],"track_axis":"TRACK_X"}),
        json!({"object":"Owner","kind":"TRACK_TO","target_location":[0.,1.,2.],"use_target_z":true})] {
        assert!(e.call_tool("rig.apply_constraint",&p).is_err());
        assert_eq!(old,serde_json::to_value(&e.scene).unwrap());
    }
    let p=json!({"object":"Owner","kind":"TRACK_TO","target_object":"Target","track_axis":"TRACK_NEGATIVE_Z","up_axis":"UP_Y"});
    let r=e.call_tool("rig.apply_constraint",&p).unwrap();assert_eq!(r["changed"],true);
    let after=serde_json::to_value(&e.scene).unwrap();
    assert_ne!(after,old);
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(old,serde_json::to_value(&e.scene).unwrap());
    e.call_tool("transaction.redo",&json!({})).unwrap();assert_eq!(after,serde_json::to_value(&e.scene).unwrap());
    e.scene.set_parent(own,Some(target)).unwrap();
    let parented=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("rig.apply_constraint",&p).is_err());assert_eq!(parented,serde_json::to_value(&e.scene).unwrap());
}
#[test]
fn slotted_action_mcp_setup_copy_source_retained_and_checked_undo(){
    let mut e=fixture();
    op(&mut e,"object.armature_add",json!({"name":"Rig"})).unwrap();
    let oid=e.scene.find_by_name("Rig").unwrap().id.0;
    op(&mut e,"object.select_all",json!({"action":"SELECT"})).unwrap();
    assert!(op(&mut e,"anim.version_bone_hide_property",json!({})).is_err());
    let keys=json!([{"frame":1.0,"value":0.0,"interpolation":"CONSTANT","handle_left":[0.5,-0.125],"handle_right":[1.75,0.25]},
        {"frame":4.0,"value":1.0,"interpolation":"LINEAR","handle_left":[3.5,0.875],"handle_right":[4.75,1.25]}]);
    let setup=json!({"actions":[
        {"name":"Data","layer_name":"Layer","keyframe_strip":true,"slots":[{"handle":1,"kind":"ARMATURE","name":"Data","curves":[{"data_path":"bones[\"Bone\"].hide","array_index":0,"keyframes":keys}]}]},
        {"name":"Object","layer_name":null,"keyframe_strip":false,"slots":[{"handle":1,"kind":"OBJECT","name":"Object","curves":[]}]}
    ],"bindings":[{"object_id":oid,"armature":"Rig","data_action":{"action":"Data","slot":1},"object_action":{"action":"Object","slot":1}}]});
    let empty=e.call_tool("animation.slotted_inspect",&json!({})).unwrap();
    let mut invalid=setup.clone();invalid["bindings"][0]["object_action"]["slot"]=json!(99);
    assert!(e.call_tool("animation.slotted_configure",&invalid).is_err());
    assert_eq!(empty,e.call_tool("animation.slotted_inspect",&json!({})).unwrap());
    e.actions.insert("Data".into(),aether_animation::Action::new("Data"));
    assert!(e.call_tool("animation.slotted_configure",&setup).is_err());
    e.actions.remove("Data");
    assert_eq!(empty,e.call_tool("animation.slotted_inspect",&json!({})).unwrap());
    e.call_tool("animation.slotted_configure",&setup).unwrap();
    let before=e.call_tool("animation.slotted_inspect",&json!({})).unwrap();
    let r=op(&mut e,"anim.version_bone_hide_property",json!({})).unwrap();
    assert_eq!(r["copied_curves"],1);
    let after=e.call_tool("animation.slotted_inspect",&json!({})).unwrap();
    let a=&after["store"]["actions"];assert_eq!(a[0],before["store"]["actions"][0]);
    let dest=&a[1]["slots"][0]["curves"][0];assert_eq!(dest["data_path"],"pose.bones[\"Bone\"].hide");
    assert_eq!(dest["keyframes"],keys);
    assert_eq!(a[1]["layer_name"],"Layer");assert_eq!(a[1]["keyframe_strip"],true);
    let again=op(&mut e,"anim.version_bone_hide_property",json!({})).unwrap();
    assert_eq!(again["changed"],false);assert_eq!(again["copied_curves"],0);
    assert_eq!(after,e.call_tool("animation.slotted_inspect",&json!({})).unwrap());
    op(&mut e,"ed.undo",json!({"editor":"SLOTTED_ACTION"})).unwrap();
    assert_eq!(before["store"],e.call_tool("animation.slotted_inspect",&json!({})).unwrap()["store"]);
    op(&mut e,"ed.redo",json!({"editor":"SLOTTED_ACTION"})).unwrap();
    assert_eq!(after,e.call_tool("animation.slotted_inspect",&json!({})).unwrap());
}

#[test]
fn native_silent_movie_decoder_and_deinterlace_mutate_real_strip_and_undo(){
    use std::{fs,time::{SystemTime,UNIX_EPOCH}};
    fn ch(tag:&[u8;4],b:&[u8])->Vec<u8>{let mut o=tag.to_vec();o.extend((b.len() as u32).to_le_bytes());o.extend(b);if b.len()%2==1{o.push(0);}o}
    fn ls(tag:&[u8;4],children:&[Vec<u8>])->Vec<u8>{let mut b=tag.to_vec();for c in children{b.extend(c);}ch(b"LIST",&b)}
    fn u32p(b:&mut [u8],i:usize,v:u32){b[i..i+4].copy_from_slice(&v.to_le_bytes());}
    let mut avih=vec![0;56];u32p(&mut avih,0,41667);u32p(&mut avih,16,1);u32p(&mut avih,24,1);u32p(&mut avih,32,1);u32p(&mut avih,36,4);
    let mut sh=vec![0;56];sh[..4].copy_from_slice(b"vids");sh[4..8].copy_from_slice(b"DIB ");
    u32p(&mut sh,20,1);u32p(&mut sh,24,24);u32p(&mut sh,32,1);u32p(&mut sh,36,16);
    let mut sf=vec![0;40];u32p(&mut sf,0,40);u32p(&mut sf,4,1);u32p(&mut sf,8,4);sf[12]=1;sf[14]=24;u32p(&mut sf,20,16);
    let bgr=[0,0,0,7,255,255,255,7,0,0,0,7,255,255,255,7];
    let mut b=b"AVI ".to_vec();
    b.extend(ls(b"hdrl",&[ch(b"avih",&avih),ls(b"strl",&[ch(b"strh",&sh),ch(b"strf",&sf)])]));b.extend(ls(b"movi",&[ch(b"00db",&bgr)]));
    let bytes=ch(b"RIFF",&b);
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let id=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir=root.join(format!("w2_movie_native_{}_{}",std::process::id(),id));
    fs::create_dir(&dir).unwrap();fs::write(dir.join("Pattern.avi"),&bytes).unwrap();fs::write(dir.join("Bad.avi"),&bytes[..bytes.len()-1]).unwrap();
    let mut e=AetherEngine::new(&dir);
    let info=|e:&mut AetherEngine|e.call_tool("sequencer.movie_info",&json!({})).unwrap();
    let pix=|e:&mut AetherEngine|e.call_tool("sequencer.movie_frame",&json!({"strip":"Pattern","timeline_frame":1})).unwrap();
    let add=|file:&str,sound:bool|json!({"filepath":file,"frame_start":1,"channel":1,"sound":sound,"adjust_playback_rate":false,"move_strips":false});
    let initial=info(&mut e);
    assert!(op(&mut e,"sequencer.movie_strip_add",add("../Pattern.avi",false)).is_err());
    assert!(op(&mut e,"sequencer.movie_strip_add",add("Pattern.avi",true)).is_err());
    assert!(op(&mut e,"sequencer.movie_strip_add",add("Bad.avi",false)).is_err());
    assert_eq!(initial,info(&mut e));
    op(&mut e,"sequencer.movie_strip_add",add("Pattern.avi",false)).unwrap();
    let before=info(&mut e);let raw=pix(&mut e);
    assert_eq!(raw["rgb_hex"],"000000ffffff000000ffffff");
    assert_eq!(before["strips"][0]["kind"],"MOVIE");
    assert!(op(&mut e,"sequencer.movie_strip_add",add("Pattern.avi",false)).is_err());
    assert_eq!(before,info(&mut e));
    assert!(e.call_tool("sequencer.movie_frame",&json!({"strip":"Pattern","timeline_frame":2})).is_err());
    op(&mut e,"sequencer.deinterlace_selected_movies",json!({})).unwrap();
    let after=info(&mut e);let filtered=pix(&mut e);
    assert_eq!(filtered["rgb_hex"],"004040ff7f7f008080ffbfbf");
    assert_eq!(after["strips"][0]["use_deinterlace"],true);
    let r=op(&mut e,"sequencer.deinterlace_selected_movies",json!({})).unwrap();assert_eq!(r["changed"],false);
    assert_eq!(after,info(&mut e));
    op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).unwrap();assert_eq!(pix(&mut e),raw);
    op(&mut e,"ed.undo",json!({"editor":"SEQUENCER"})).unwrap();assert!(e.sequencer.strips.is_empty());
    assert!(e.call_tool("sequencer.movie_frame",&json!({"strip":"Pattern","timeline_frame":1})).is_err());
    op(&mut e,"ed.redo",json!({"editor":"SEQUENCER"})).unwrap();assert_eq!(pix(&mut e),raw);
    op(&mut e,"ed.redo",json!({"editor":"SEQUENCER"})).unwrap();assert_eq!(pix(&mut e),filtered);
    drop(e);fs::remove_file(dir.join("Pattern.avi")).unwrap();fs::remove_file(dir.join("Bad.avi")).unwrap();fs::remove_dir(&dir).unwrap();
}

#[test]
fn ordered_socket_graph_move_mutates_actual_schema_and_guards_real_wires(){
    let mut e=fixture();
    let mut cfg=json!({"tree":"SocketGraph","editor_graph":{
        "graph":{"inputs":{},"nodes":[
            {"id":"Main","operation":{"op":"catalog","bl_idname":"GeometryNodeFieldToList","outputs":{"List_0":{"kind":"List"},"List_1":{"kind":"List"}}},
                "sockets":{"Field_1":{"source":"link","value":{"node":"Src","port":"Vector"}}}},
            {"id":"Src","operation":{"op":"catalog","bl_idname":"ShaderNodeCombineXYZ","outputs":{"Vector":{"kind":"Vec3"}}},"sockets":{}}
        ],"outputs":{}},"input_types":{"Main":{"Field_0":"Float","Field_1":"Vec3"},"Src":{}},
        "collections":[{"owner":"Main","collection":"list_items","items":{"prefix":"Field_","next_identifier":2,"active":1,"items":[
            {"id":0,"name":"Scalar","kind":"Float","socket_type":"FLOAT","socket_identifiers":{"Main:IN":"Field_0","Main:OUT":"List_0"}},
            {"id":1,"name":"Vector","kind":"Vec3","socket_type":"VECTOR","socket_identifiers":{"Main:IN":"Field_1","Main:OUT":"List_1"}}
        ]}}],"pairs":{},"active_node":"Main"}});
    let mut bad=cfg.clone();bad["editor_graph"]["input_types"]["Main"]["Field_1"]=json!("Float");
    assert!(e.call_tool("node.socket_graph_configure",&bad).is_err());
    let mut bad=cfg.clone();bad["editor_graph"]["collections"][0]["items"]["items"][1]["socket_identifiers"]["Main:OUT"]=json!("Wrong_1");
    assert!(e.call_tool("node.socket_graph_configure",&bad).is_err());
    let mut bad=cfg.clone();bad["editor_graph"]["collections"][0]["items"]["active"]=json!(99);
    assert!(e.call_tool("node.socket_graph_configure",&bad).is_err());
    assert!(op(&mut e,"node.field_to_list_item_move",json!({"tree":"SocketGraph","direction":"UP"})).is_err());
    e.call_tool("node.socket_graph_configure",&cfg).unwrap();
    let snap=|e:&mut AetherEngine| e.call_tool("node.socket_graph_inspect",&json!({"tree":"SocketGraph"})).unwrap();
    let before=snap(&mut e);
    assert!(op(&mut e,"node.field_to_list_item_move",json!({"tree":"SocketGraph","node_id":"Src"})).is_err());
    assert!(op(&mut e,"node.closure_input_item_move",json!({"tree":"SocketGraph"})).is_err());
    assert_eq!(snap(&mut e),before);
    op(&mut e,"node.field_to_list_item_move",json!({"tree":"SocketGraph","direction":"UP"})).unwrap();
    let after=snap(&mut e);
    assert_eq!(after["graph"],before["graph"]);
    assert_eq!(after["collections"][0]["items"]["active"],1);
    assert_eq!(after["collections"][0]["active_index"],0);
    assert_eq!(after["collections"][0]["ordered_ports"]["Main:IN"],json!(["Field_1","Field_0"]));
    let no_change=op(&mut e,"node.field_to_list_item_move",json!({"tree":"SocketGraph","direction":"UP"})).unwrap();
    assert_eq!(no_change["changed"],false);assert_eq!(after,snap(&mut e));
    cfg["replace"]=json!(false);assert!(e.call_tool("node.socket_graph_configure",&cfg).is_err());
    op(&mut e,"ed.undo",json!({"editor":"SOCKET_ITEMS","tree":"SocketGraph"})).unwrap();
    assert_eq!(snap(&mut e)["collections"],before["collections"]);
    op(&mut e,"ed.redo",json!({"editor":"SOCKET_ITEMS","tree":"SocketGraph"})).unwrap();
    assert_eq!(snap(&mut e),after);
}

#[test]
fn scoped_sculpt_mask_filter_actual_point_mask_invalid_context_and_undo(){
    let mut e=fixture();
    let m=aether_geometry::Mesh::new("Grid",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![
        aether_geometry::Face{vertices:vec![0,1,2,3],material_index:0,smooth:false}
    ]);
    e.scene.add_object("Grid",m.clone(),Default::default());e.scene.add_object("Other",m,Default::default());
    let old=serde_json::to_value(&e.scene).unwrap();
    assert!(op(&mut e,"sculpt.mask_filter",json!({"object":"Grid"})).is_err());
    assert!(e.call_tool("sculpt.mask_context_set",&json!({"object":"Grid","mask":[0.,1.,0.,2.]})).is_err());
    assert_eq!(old,serde_json::to_value(&e.scene).unwrap());
    e.call_tool("sculpt.mask_context_set",&json!({"object":"Grid","mask":[0.,1.,0.,0.],
        "hide_vert":[false,false,false,false],"hide_poly":[false]})).unwrap();
    op(&mut e,"sculpt.sculptmode_toggle",json!({"object":"Grid"})).unwrap();
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(op(&mut e,"sculpt.mask_filter",json!({"object":"Other","filter_type":"GROW"})).is_err());
    assert!(op(&mut e,"sculpt.mask_filter",json!({"object":"Grid","filter_type":"NOT_A_FILTER"})).is_err());
    assert!(op(&mut e,"sculpt.dynamic_topology_toggle",json!({"object":"Grid"})).is_err()); // nontriangular source
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"sculpt.mask_filter",json!({"object":"Grid","filter_type":"GROW","iterations":1,"auto_iteration_count":false})).unwrap();
    let r=e.call_tool("sculpt.mask_inspect",&json!({"object":"Grid"})).unwrap();
    assert_eq!(r["mask"],json!([1.0,1.0,1.0,0.0]));
    assert_eq!(r["sculpt_active"],true);assert_eq!(r["dyntopo"],false);
    let after=serde_json::to_value(&e.scene).unwrap();
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    e.call_tool("transaction.redo",&json!({})).unwrap();assert_eq!(after,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"object.mode_set",json!({"object":"Grid","mode":"OBJECT"})).unwrap();
    assert!(op(&mut e,"sculpt.mask_filter",json!({"object":"Grid","filter_type":"GROW"})).is_err());
    assert_eq!(after,serde_json::to_value(&e.scene).unwrap());
}
#[test]
fn scoped_modal_mesh_selection_rails_and_checked_invalid_operators(){
    let mut e=fixture();
    let p=vec![[0.,0.,0.],[1.,0.,0.],[3.,0.,0.],[0.,1.,0.],[1.,1.,0.],[3.,1.,0.]];
    let f=vec![aether_geometry::Face{vertices:vec![0,1,4,3],material_index:0,smooth:false},
        aether_geometry::Face{vertices:vec![1,2,5,4],material_index:0,smooth:false}];
    let oid=e.scene.add_object("Grid",aether_geometry::Mesh::new("Grid",p,f),Default::default());
    let selection=json!({"mode":"VERT","verts":[1],"edges":[],"faces":[],"hidden_verts":[],"hidden_edges":[],"hidden_faces":[],
        "active_vert":1,"active_face":null});
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(op(&mut e,"transform.vert_slide",json!({"object":"Grid","rails":{"1":[2,0]},"value":0.25})).is_err());
    let mut bad=selection.clone();bad["verts"]=json!([999]);
    assert!(e.call_tool("mesh.edit_context_set",&json!({"object":"Grid","selection":bad})).is_err());
    assert_eq!(before,serde_json::to_value(&e.scene).unwrap());
    e.call_tool("mesh.edit_context_set",&json!({"object":"Grid","selection":selection})).unwrap();
    let selected=serde_json::to_value(&e.scene).unwrap();
    assert!(op(&mut e,"transform.vert_slide",json!({"object":"Grid","rails":{"1":[5,0]},"value":0.25})).is_err());
    assert!(op(&mut e,"transform.vert_slide",json!({"object":"Grid","rails":{"1":[2,0]},"value":-0.25})).is_err());
    assert!(op(&mut e,"mesh.loopcut",json!({"object":"Grid","edge":[99,100],"number_cuts":1})).is_err());
    assert_eq!(selected,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"transform.vert_slide",json!({"object":"Grid","rails":{"1":[2,0]},"value":0.25,"correct_uv":false})).unwrap();
    assert_eq!(e.scene.objects[&oid].source_mesh.vertices[1],[1.5,0.,0.]);
    let slid=serde_json::to_value(&e.scene).unwrap();
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(selected,serde_json::to_value(&e.scene).unwrap());
    e.call_tool("transaction.redo",&json!({})).unwrap();assert_eq!(slid,serde_json::to_value(&e.scene).unwrap());
    op(&mut e,"object.mode_set",json!({"object":"Grid","mode":"OBJECT"})).unwrap();
    assert!(op(&mut e,"mesh.loopcut",json!({"object":"Grid","edge":[0,3],"number_cuts":1})).is_err());
    assert_eq!(slid,serde_json::to_value(&e.scene).unwrap());
}


fn tiny_clip_avi(width:u32,height:u32,frames:u32,color:[u8;3])->Vec<u8>{
    fn ch(tag:&[u8;4],b:&[u8])->Vec<u8>{
        let mut v=tag.to_vec();v.extend((b.len() as u32).to_le_bytes());v.extend(b);
        if b.len()%2!=0{v.push(0)}v
    }
    fn ls(tag:&[u8;4],v:&[Vec<u8>])->Vec<u8>{
        let mut b=tag.to_vec();for c in v{b.extend(c)}ch(b"LIST",&b)
    }
    fn u(b:&mut [u8],i:usize,n:u32){b[i..i+4].copy_from_slice(&n.to_le_bytes());}
    let stride=(width*3).div_ceil(4)*4;let size=stride*height;
    let mut avih=vec![0;56];u(&mut avih,0,41667);u(&mut avih,16,frames);u(&mut avih,24,1);u(&mut avih,32,width);u(&mut avih,36,height);
    let mut sh=vec![0;56];sh[..4].copy_from_slice(b"vids");sh[4..8].copy_from_slice(b"DIB ");
    u(&mut sh,20,1);u(&mut sh,24,24);u(&mut sh,32,frames);u(&mut sh,36,size);
    let mut sf=vec![0;40];u(&mut sf,0,40);u(&mut sf,4,width);u(&mut sf,8,height);sf[12]=1;sf[14]=24;u(&mut sf,20,size);
    let mut pixels=vec![0;size as usize];
    for y in 0..height as usize{for x in 0..width as usize{
        let i=y*stride as usize+x*3;pixels[i..i+3].copy_from_slice(&[color[2],color[1],color[0]]);
    }}
    let mut b=b"AVI ".to_vec();
    b.extend(ls(b"hdrl",&[ch(b"avih",&avih),ls(b"strl",&[ch(b"strh",&sh),ch(b"strf",&sf)])]));
    b.extend(ls(b"movi",&vec![ch(b"00db",&pixels);frames as usize]));ch(b"RIFF",&b)
}

#[test]
fn clip_media_source_reload_is_atomic_and_undo_does_not_write(){
    use std::{fs,time::{SystemTime,UNIX_EPOCH}};
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let id=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir=root.join(format!("w2_clip_media_test_{}_{}",std::process::id(),id));
    fs::create_dir(&dir).unwrap();
    let a=tiny_clip_avi(1,4,1,[1,2,3]);let b=tiny_clip_avi(2,4,2,[7,8,9]);
    let path=dir.join("Clip.avi");let other=dir.join("Other.avi");
    fs::write(&path,&a).unwrap();fs::write(&other,&b).unwrap();
    let mut e=AetherEngine::new(&dir);
    let p=json!({"directory":".","files":[{"name":"Clip.avi"}],"relative_path":false});
    let inf=|e:&mut AetherEngine|e.call_tool("clip.media_info",&json!({})).unwrap();
    let pix=|e:&mut AetherEngine,f:i32|e.call_tool("clip.media_frame",&json!({"clip_frame":f})).unwrap();
    assert!(op(&mut e,"clip.reload",json!({})).is_err());
    assert!(e.call_tool("clip.media_info",&json!({})).is_err());
    let init=serde_json::to_value(&e.w149.clip).unwrap();
    assert!(op(&mut e,"clip.open",json!({"directory":".","files":[{"name":"../Clip.avi"}]})).is_err());
    assert_eq!(init,serde_json::to_value(&e.w149.clip).unwrap());
    op(&mut e,"clip.open",p.clone()).unwrap();
    let opened=inf(&mut e);let rgb_a=pix(&mut e,1);
    assert_eq!(opened["size"],json!([1,4]));assert_eq!(opened["frame_duration"],1);
    assert_eq!(rgb_a["rgb_hex"],"010203010203010203010203");
    op(&mut e,"ed.undo",json!({"editor":"CLIP"})).unwrap();
    assert!(e.w149.clip.w2_media.is_none());assert_eq!(init,serde_json::to_value(&e.w149.clip).unwrap());
    op(&mut e,"ed.redo",json!({"editor":"CLIP"})).unwrap();assert_eq!(inf(&mut e),opened);
    op(&mut e,"clip.add_marker",json!({"name":"Tracking","frame":1,"location":[0.25,0.5]})).unwrap();
    let tracked=inf(&mut e);
    assert_eq!(tracked["tracks"],json!([{"name":"Tracking","markers":[[1,[0.25,0.5]]]}]));
    assert_eq!(op(&mut e,"clip.open",p.clone()).unwrap()["changed"],false);assert_eq!(inf(&mut e),tracked);
    assert!(op(&mut e,"clip.open",json!({"directory":".","files":[{"name":"Other.avi"}]})).is_err());
    assert!(op(&mut e,"clip.set_active_clip",json!({"clip":"Other.avi"})).is_err());
    assert_eq!(inf(&mut e),tracked);
    // Disk changes by synthetic fixture owner, never by production operator.
    fs::write(&path,&b[..b.len()-1]).unwrap();
    assert!(op(&mut e,"clip.reload",json!({})).is_err());assert_eq!(inf(&mut e),tracked);assert_eq!(pix(&mut e,1),rgb_a);
    fs::write(&path,&b).unwrap();
    // Open same clip keeps cached bytes; reload is explicit.
    assert_eq!(op(&mut e,"clip.open",p.clone()).unwrap()["changed"],false);assert_eq!(inf(&mut e),tracked);
    e.call_tool("transaction.begin",&json!({"label":"outer"})).unwrap();
    assert!(op(&mut e,"clip.reload",json!({})).is_err());assert_eq!(inf(&mut e),tracked);
    e.call_tool("transaction.rollback",&json!({})).unwrap();
    op(&mut e,"clip.reload",json!({})).unwrap();
    let after=inf(&mut e);let rgb_b=pix(&mut e,2);
    assert_eq!(after["size"],json!([2,4]));assert_eq!(after["frame_duration"],2);
    assert_eq!(after["tracks"],tracked["tracks"]);assert_eq!(rgb_b["rgb_hex"],"070809".repeat(8));
    assert!(e.call_tool("clip.media_frame",&json!({"clip_frame":3})).is_err());
    op(&mut e,"ed.undo",json!({"editor":"CLIP"})).unwrap();
    assert_eq!(inf(&mut e)["size"],opened["size"]);assert_eq!(inf(&mut e)["tracks"],tracked["tracks"]);assert_eq!(pix(&mut e,1),rgb_a);
    assert_eq!(fs::read(&path).unwrap(),b);
    op(&mut e,"ed.redo",json!({"editor":"CLIP"})).unwrap();assert_eq!(inf(&mut e),after);assert_eq!(pix(&mut e,2),rgb_b);
    assert_eq!(fs::read(&path).unwrap(),b);
    // Explicit replace moves to another actual loaded clip; undo restores both
    // old source and marker identity, not merely the old name.
    op(&mut e,"clip.open",json!({"directory":".","files":[{"name":"Other.avi"}],"replace":true})).unwrap();
    assert_eq!(inf(&mut e)["name"],"Other.avi");assert_eq!(inf(&mut e)["tracks"],json!([]));
    op(&mut e,"ed.undo",json!({"editor":"CLIP"})).unwrap();
    assert_eq!(inf(&mut e)["name"],"Clip.avi");assert_eq!(inf(&mut e)["tracks"],tracked["tracks"]);
    drop(e);fs::remove_file(path).unwrap();fs::remove_file(other).unwrap();fs::remove_dir(dir).unwrap();
}


#[test]
fn checked_copy_limits_mcp_is_explicit_atomic_and_never_implicit_floor(){
    use aether_math::Transform;
    let mut e=fixture();
    let m=aether_geometry::Mesh::new("OwnerMesh",vec![],vec![]);
    let own=Transform{location:[0.2,-0.4,0.7],rotation_euler:[0.3,-0.48,0.21],scale:[1.1,0.82,1.3]};
    let tar=Transform{location:[1.3,1.1,-0.6],rotation_euler:[-0.2,0.37,1.2],scale:[0.7,1.3,1.7]};
    let oid=e.scene.add_object("Owner",m.clone(),own);let tid=e.scene.add_object("Target",m,tar);
    let initial=serde_json::to_value(&e.scene).unwrap();
    let apply=|e:&mut AetherEngine,p:Value|e.call_tool("rig.apply_constraint",&p);
    for p in [
        json!({"object":"Owner","height_z":100}),
        json!({"object":"Owner","kind":"DOES_NOT_EXIST","height_z":100}),
        json!({"object":"Owner","kind":"COPY_LOCATION"}),
        json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Owner"}),
        json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Target","target_location":[1,2,3]}),
        json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Target","axes":[true,false]}),
        json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Target","owner_space":"LOCAL"}),
        json!({"object":"Owner","kind":"COPY_SCALE","target_scale":[0,1,1]}),
        json!({"object":"Owner","kind":"COPY_SCALE","target_object":"Target","use_add":true}),
        json!({"object":"Owner","kind":"COPY_ROTATION","target_object":"Target","mix_mode":"UNKNOWN"}),
        json!({"object":"Owner","kind":"LIMIT_SCALE","min":[0,null,null]}),
        json!({"object":"Owner","kind":"LIMIT_LOCATION"}),
        json!({"object":"Owner","kind":"LIMIT_DISTANCE","target_object":"Target","distance":-1}),
        json!({"object":"Owner","kind":"FLOOR"}),
        json!({"object":"Owner","kind":"FLOOR","height_z":10,"influence":2})
    ]{
        assert!(apply(&mut e,p).is_err());
        assert_eq!(serde_json::to_value(&e.scene).unwrap(),initial);
    }
    // Persistent COPY_LOCATION is now supported by R10 canonical Scene;
    // R9 remaining unsupported stack type and legacy faux alias must still fail.
    assert!(op(&mut e,"object.constraint_add",json!({"object":"Owner","type":"COPY_ROTATION"})).is_err());
    assert!(op(&mut e,"object.constraint_add",json!({"object":"Owner","kind":"COPY_LOCATION","target_location":[1,2,3]})).is_err());
    assert_eq!(serde_json::to_value(&e.scene).unwrap(),initial);
    let r=apply(&mut e,json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Target","axes":[true,false,true],"invert":[true,false,true],"influence":0.5})).unwrap();
    assert_eq!(r["changed"],true);
    let t=e.scene.objects[&oid].transform;
    for (a,b) in t.location.iter().zip([-0.55,-0.4,0.65]){assert!((a-b).abs()<1e-12);}
    let after=serde_json::to_value(&e.scene).unwrap();
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(serde_json::to_value(&e.scene).unwrap(),initial);
    e.call_tool("transaction.redo",&json!({})).unwrap();assert_eq!(serde_json::to_value(&e.scene).unwrap(),after);
    e.call_tool("transaction.undo",&json!({})).unwrap();
    assert!(!apply(&mut e,json!({"object":"Owner","kind":"FLOOR","height_z":-2.0})).unwrap()["changed"].as_bool().unwrap());
    assert_eq!(serde_json::to_value(&e.scene).unwrap(),initial);
    let r=apply(&mut e,json!({"object":"Owner","kind":"LIMIT_DISTANCE","target_object":"Target","distance":0.0,"limit_mode":"LIMITDIST_ONSURFACE"})).unwrap();
    assert!((r["effective_radius"].as_f64().unwrap()-(aether_math::Vec3::from_array(own.location)-aether_math::Vec3::from_array(tar.location)).length()).abs()<1e-12);
    assert_eq!(r["changed"],false);assert_eq!(serde_json::to_value(&e.scene).unwrap(),initial);
    e.scene.set_parent(oid,Some(tid)).unwrap();let parented=serde_json::to_value(&e.scene).unwrap();
    assert!(apply(&mut e,json!({"object":"Owner","kind":"COPY_LOCATION","target_location":[1,2,3]})).is_err());
    assert_eq!(serde_json::to_value(&e.scene).unwrap(),parented);
    e.scene.set_parent(oid,None).unwrap();
    let baseline=serde_json::to_value(&e.scene).unwrap();
    e.call_tool("transaction.begin",&json!({"label":"outer constraint"})).unwrap();
    apply(&mut e,json!({"object":"Owner","kind":"COPY_ROTATION","target_object":"Target","mix_mode":"BEFORE","euler_order":"YZX","influence":0.37})).unwrap();
    assert_ne!(serde_json::to_value(&e.scene).unwrap(),baseline);
    e.call_tool("transaction.rollback",&json!({})).unwrap();assert_eq!(serde_json::to_value(&e.scene).unwrap(),baseline);
}


#[test]
fn persistent_constraint_mcp_lifecycle_evaluates_canonical_scene_and_guards_raw_tools(){
    use aether_math::Transform;
    let mut e=fixture();let mesh=aether_geometry::Mesh::create_box("Constraint",[2.,2.,2.]);
    let owner=e.scene.add_object("Owner",mesh.clone(),Transform{location:[1.,0.,0.],..Default::default()});
    let target=e.scene.add_object("Target",mesh,Transform{location:[4.,2.,-1.],..Default::default()});
    let inspect=|e:&mut AetherEngine,name:&str| e.call_tool("constraint.inspect",&json!({"object":name})).unwrap();
    let raw=e.scene.objects[&owner].transform;
    let added=op(&mut e,"object.constraint_add",json!({"object":"Owner","type":"COPY_LOCATION"})).unwrap();
    let id=added["affected_id"].as_str().unwrap().to_string();let s=inspect(&mut e,"Owner");
    assert_eq!(s["stack"][0]["id"],id);assert_eq!(s["stack"][0]["target"],Value::Null);
    assert_eq!(s["evaluated_matrix"][0][3],1.);assert_eq!(e.scene.objects[&owner].transform,raw);
    e.call_tool("constraint.configure",&json!({"object":"Owner","constraint_id":id,"target_object":"Target","influence":0.5})).unwrap();
    let s=inspect(&mut e,"Owner");assert_eq!(s["stack"][0]["target"],"Target");assert_eq!(s["evaluated_matrix"][0][3],2.5);
    assert_eq!(e.scene.objects[&owner].transform,raw);
    let frame=e.call_tool("scene.evaluate_frame",&json!({"frame":1.0})).unwrap();
    let actual=frame["objects"].as_array().unwrap().iter().find(|o|o["name"]=="Owner").unwrap();
    assert_eq!(actual["matrix"][0][3],2.5);assert_eq!(actual["world_bounds"]["min"][0],1.5);
    let all=e.call_tool("scene.inspect",&json!({})).unwrap();let inspected=all["data"]["objects"].as_array().unwrap().iter().find(|o|o["name"]=="Owner").unwrap();
    assert_eq!(inspected["world_location_m"][0],2.5);assert_eq!(inspected["location"][0],1.0);assert_eq!(inspected["world_matrix_context"],"canonical_constraint_graph");
    let before=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("rig.apply_constraint",&json!({"object":"Owner","kind":"COPY_LOCATION","target_object":"Target"})).is_err());
    assert!(e.call_tool("rig.apply_constraint",&json!({"object":"Target","kind":"COPY_LOCATION","target_object":"Owner"})).is_err());
    assert!(e.call_tool("rig.apply_constraint",&json!({"object":"Target","kind":"TRACK_TO","target_object":"Owner"})).is_err());
    assert!(e.call_tool("goal.solve_clearance",&json!({"movable":"Owner","fixed":"Target"})).is_err());
    let mut options=serde_json::Map::new();options.insert(owner.0.to_string(),json!([{"target":target.0,"axes":[true,true,true],"invert":[false,false,false],"use_offset":false,"influence":1.}]));
    assert!(e.call_tool("scene.evaluate_frame",&json!({"frame":1.0,"options":{"copy_location":options}})).is_err());
    assert_eq!(serde_json::to_value(&e.scene).unwrap(),before);
    // Native cycle preflight, cross-owner stable ID and unsupported types.
    let r=op(&mut e,"object.constraint_add",json!({"object":"Target","type":"COPY_LOCATION"})).unwrap();
    let other_id=r["affected_id"].as_str().unwrap().to_string();let stage=serde_json::to_value(&e.scene).unwrap();
    assert!(e.call_tool("constraint.configure",&json!({"object":"Target","constraint_id":other_id,"target_object":"Owner"})).is_err());
    assert!(e.call_tool("constraint.configure",&json!({"object":"Owner","constraint_id":other_id,"target_object":"Target"})).is_err());
    assert!(op(&mut e,"object.constraint_add",json!({"object":"Owner","type":"COPY_ROTATION"})).is_err());
    assert!(op(&mut e,"constraint.copy",json!({"object":"Owner","constraint":"Copy Location","owner":"BONE"})).is_err());
    assert_eq!(serde_json::to_value(&e.scene).unwrap(),stage);
    let r=e.call_tool("constraint.configure",&json!({"object":"Owner","constraint_id":id,"target_object":"Owner"})).unwrap();
    assert_eq!(r["target_applied"],false);assert_eq!(inspect(&mut e,"Owner")["stack"][0]["target"],Value::Null);
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(inspect(&mut e,"Owner")["stack"][0]["target"],"Target");
    let r=e.call_tool("constraint.configure",&json!({"object":"Owner","constraint_id":id,"influence":2.0})).unwrap();
    assert_eq!(r["state"]["stack"][0]["influence"],1.);
    let r=op(&mut e,"object.duplicate",json!({"object":"Owner","new_name":"Owner.001","linked":false})).unwrap();assert_eq!(r["status"],"FINISHED");
    let duplicate=inspect(&mut e,"Owner.001");assert_eq!(duplicate["stack"][0]["target"],"Target");assert_ne!(duplicate["stack"][0]["id"],id);
    let before_delete=serde_json::to_value(&e.scene).unwrap();
    let r=op(&mut e,"object.delete",json!({"object":"Target"})).unwrap();assert_eq!(r["status"],"FINISHED");
    assert_eq!(inspect(&mut e,"Owner")["stack"][0]["target"],Value::Null);assert_eq!(inspect(&mut e,"Owner.001")["stack"][0]["target"],Value::Null);
    assert!(!e.scene.objects.contains_key(&target));assert_eq!(e.scene.objects[&owner].transform,raw);
    e.call_tool("transaction.undo",&json!({})).unwrap();assert_eq!(serde_json::to_value(&e.scene).unwrap(),before_delete);
    assert_eq!(inspect(&mut e,"Owner.001")["stack"][0]["target"],"Target");
    e.call_tool("transaction.redo",&json!({})).unwrap();assert_eq!(inspect(&mut e,"Owner.001")["stack"][0]["target"],Value::Null);
    e.scene.validate_object_constraints().unwrap();
}

#[test]
fn persistent_constraint_legacy_delete_routes_unlink_every_target_without_dangling(){
    use aether_math::Transform;
    for (operator,p) in [
        ("ed.lib_id_unlink",json!({"id":"Target"})),
        ("outliner.collection_hierarchy_delete",json!({"collection":"DeleteMe"})),
        ("outliner.id_operation",json!({"name":"Target","type":"DELETE"})),
        ("outliner.object_operation",json!({"name":"Target","type":"DELETE"})),
        ("outliner.delete",json!({"name":"Target"})),
        ("outliner.id_delete",json!({"name":"Target"})),
    ]{
        let mut e=fixture();let m=aether_geometry::Mesh::create_box("Constraint",[1.,1.,1.]);
        let owner=e.scene.add_object("Owner",m.clone(),Transform::default());
        let target=e.scene.add_object("Target",m,Transform{location:[2.,0.,0.],..Default::default()});
        e.scene.objects.get_mut(&target).unwrap().collection="DeleteMe".into();
        op(&mut e,"object.constraint_add",json!({"object":"Owner","type":"COPY_LOCATION"})).unwrap();
        e.call_tool("constraint.configure",&json!({"object":"Owner","constraint":"Copy Location","target_object":"Target"})).unwrap();
        assert_eq!(e.scene.evaluated_object_world_matrix(owner).unwrap().m[0][3],2.0);
        let r=op(&mut e,operator,p);assert!(r.is_ok(),"{operator}: {r:?}");
        assert!(!e.scene.objects.contains_key(&target),"{operator} did not delete target");
        assert_eq!(e.scene.constraints_for(owner).unwrap()[0].target(),None,"{operator} left dangling target");
        assert_eq!(e.scene.evaluated_object_world_matrix(owner).unwrap().m[0][3],0.0);
        e.scene.validate_object_constraints().unwrap();
    }
    let mut e=fixture();let m=aether_geometry::Mesh::create_box("Constraint",[1.,1.,1.]);
    let owner=e.scene.add_object("Owner",m.clone(),Transform::default());
    let target=e.scene.add_object("Target",m,Transform{location:[2.,0.,0.],..Default::default()});
    op(&mut e,"object.constraint_add",json!({"object":"Owner","type":"COPY_LOCATION"})).unwrap();
    e.call_tool("constraint.configure",&json!({"object":"Owner","constraint":"Copy Location","target_object":"Target"})).unwrap();
    op(&mut e,"outliner.object_operation",json!({"name":"Owner","type":"DUPLICATE"})).unwrap();
    let dup=e.scene.find_by_name("Owner.001").unwrap().id;
    let x=e.scene.constraints_for(dup).unwrap();assert_eq!(x[0].target(),Some(target));
    assert_ne!(x[0].id,e.scene.constraints_for(owner).unwrap()[0].id);
    e.scene.validate_object_constraints().unwrap();
}

#[test]
fn png_truncation_crc_and_atomic_file_history() {
    let png: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 240, 255, 63, 0, 6, 254, 2, 254, 12, 117, 137, 222, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];
    let mut e = fixture();
    struct TempFile(std::path::PathBuf);
    impl Drop for TempFile {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }
    let path = e.repo_root.join("tests").join(format!("one_{}_{}.png", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::File::create_new(&path).unwrap();
    let _guard = TempFile(path.clone());
    let relative = path.strip_prefix(&e.repo_root).unwrap();
    let params = json!({"filepath":relative});
    let snapshot = e.call_tool("image.file_info",&json!({})).unwrap();
    for n in [0,7,8,17,33,png.len()-1] {
        std::fs::write(&path,&png[..n]).unwrap();
        assert!(op(&mut e,"image.open",params.clone()).is_err());
    }
    let mut bad = png.to_vec();
    bad[45] ^= 1;
    std::fs::write(&path,bad).unwrap();
    assert!(op(&mut e,"image.open",params.clone()).is_err());
    assert_eq!(e.call_tool("image.file_info",&json!({})).unwrap(),snapshot);
    std::fs::write(&path,png).unwrap();
    op(&mut e,"image.open",params).unwrap();
    let pixels = e.call_tool("image.file_pixels",&json!({})).unwrap();
    assert_eq!(pixels["pixels"],json!([[1.0,0.0,1.0,1.0]]));
    std::fs::write(&path,[]).unwrap();
    assert!(op(&mut e,"image.reload",json!({})).is_err());
    assert_eq!(e.call_tool("image.file_pixels",&json!({})).unwrap(),pixels);
    op(&mut e,"ed.undo",json!({"editor":"IMAGE_EDITOR"})).unwrap();
    assert!(e.w142.images.is_empty());
    op(&mut e,"ed.redo",json!({"editor":"IMAGE_EDITOR"})).unwrap();
    assert_eq!(e.call_tool("image.file_pixels",&json!({})).unwrap(),pixels);
}

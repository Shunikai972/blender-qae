use aether_scene::{Scene,object_constraints::{ObjectConstraintKind,CopyLocationConfig},frame::{FrameRuntime,FrameOptions,FrameDemand}};
use aether_core::{ObjectId,ConstraintId};
use aether_geometry::Mesh;
use aether_math::Transform;
use serde_json::{json,Value,Map};
fn obj(s:&mut Scene,name:&str,loc:[f64;3],mesh:bool)->ObjectId{
    let data=if mesh{Mesh::new(name,vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![aether_geometry::Face{vertices:vec![0,1,2],material_index:0,smooth:false}])}else{Mesh::new(name,vec![],vec![])};
    let id=s.add_object(name,data,Transform{location:loc,..Default::default()});if !mesh{s.objects.get_mut(&id).unwrap().object_type="EMPTY".into();}id
}
fn change(s:&mut Scene,o:ObjectId,id:ConstraintId,edit:impl FnOnce(&mut aether_scene::object_constraints::ObjectConstraintRecord)){
    let mut r=s.constraints_for(o).unwrap().iter().find(|c|c.id==id).unwrap().clone();edit(&mut r);s.replace_object_constraint(o,id,r).unwrap();
}
fn world(s:&Scene,id:ObjectId)->[f64;3]{
    let m=s.evaluated_object_world_matrix(id).unwrap();[m.m[0][3],m.m[1][3],m.m[2][3]]
}
fn state(s:&Scene,id:ObjectId)->Value{
    let c:Vec<_>=s.constraints_for(id).unwrap().iter().map(|r|{
        let ObjectConstraintKind::CopyLocation(c)=&r.kind;
        json!({"name":r.name,"type":"COPY_LOCATION","target":c.target.map(|t|s.objects[&t].name.clone()),"axes":c.axes,"invert":c.invert,"offset":c.use_offset,"influence":r.influence,"mute":r.mute,"owner_space":"WORLD","target_space":"WORLD"})
    }).collect();json!({"base":s.objects[&id].transform.location,"world":world(s,id),"constraints":c})
}
fn main(){
    let mut s=Scene::new("Constraint lifecycle");let a=obj(&mut s,"Owner",[1.,2.,3.],false);let b=obj(&mut s,"TargetB",[4.,-2.,7.],false);let c=obj(&mut s,"TargetC",[-3.,6.,9.],false);
    let mut out=Map::new();let x=s.add_copy_location_constraint(a).unwrap();out.insert("default_none".into(),state(&s,a));
    change(&mut s,a,x,|r|{r.influence=0.25;r.kind=ObjectConstraintKind::CopyLocation(CopyLocationConfig{target:Some(b),axes:[true,false,true],invert:[false,false,true],use_offset:true});});out.insert("single".into(),state(&s,a));
    let y=s.add_copy_location_constraint_with_target(a,Some(c)).unwrap();change(&mut s,a,y,|r|{r.influence=0.5;r.kind=ObjectConstraintKind::CopyLocation(CopyLocationConfig{target:Some(c),axes:[false,true,false],..Default::default()});});out.insert("stack".into(),state(&s,a));
    change(&mut s,a,y,|r|r.mute=true);out.insert("mute_second".into(),state(&s,a));change(&mut s,a,y,|r|r.mute=false);
    change(&mut s,a,y,|r|r.name="Copy Location".into());out.insert("duplicate_name".into(),state(&s,a));
    assert!(s.move_object_constraint(a,y,0).unwrap());out.insert("moved".into(),state(&s,a));s.move_object_constraint(a,y,1).unwrap();
    let d=s.duplicate_object(a,"Owner.001",false).unwrap();let dx=s.constraints_for(d).unwrap()[0].id;assert_ne!(x,dx);
    out.insert("duplicate".into(),json!({"name":"Owner.001","owner":state(&s,a),"duplicate":state(&s,d)}));
    change(&mut s,d,dx,|r|r.influence=0.9);out.insert("separate_edit".into(),json!({"owner":state(&s,a),"duplicate":state(&s,d)}));
    s.set_location("TargetB",[-2.,0.6f32 as f64,1.3f32 as f64]).unwrap();out.insert("target_move".into(),json!({"owner":state(&s,a),"duplicate":state(&s,d)}));
    let path=std::env::current_dir().unwrap().join(format!("target/codex_w2_core/constraint_lifecycle_{}.json",std::process::id()));
    let snapshot=serde_json::to_vec(&s).unwrap();s.save_json_atomic(&path).unwrap();s=Scene::load_json_checked(&path,10_000_000).unwrap();std::fs::remove_file(path).unwrap();assert_eq!(snapshot,serde_json::to_vec(&s).unwrap());
    assert_eq!(s.constraints_for(a).unwrap()[0].id,x);assert_eq!(s.constraints_for(d).unwrap()[0].id,dx);
    out.insert("reload".into(),json!({"owner":state(&s,a),"duplicate":state(&s,d)}));
    s.remove_object_checked(b).unwrap();out.insert("delete_target".into(),json!({"owner":state(&s,a),"duplicate":state(&s,d)}));
    s.remove_object_constraint(a,x).unwrap();out.insert("remove_one".into(),state(&s,a));
    let active=obj(&mut s,"JoinActive",[0.;3],true);let source=obj(&mut s,"JoinSource",[3.,0.,0.],true);let witness=obj(&mut s,"JoinWitness",[1.;3],false);
    let ax=s.add_copy_location_constraint(active).unwrap();let sx=s.add_copy_location_constraint_with_target(source,Some(c)).unwrap();change(&mut s,source,sx,|r|r.mute=true);s.add_copy_location_constraint_with_target(witness,Some(source)).unwrap();
    s.join_source_meshes("JoinActive",&["JoinSource".into()]).unwrap();assert_eq!(s.constraints_for(active).unwrap()[0].id,ax);assert!(!s.object_constraints.contains_key(&source));
    out.insert("join".into(),json!({"active":state(&s,active),"witness":state(&s,witness),"source_exists":s.objects.contains_key(&source),"active_vertices":s.objects[&active].source_mesh.vertices.len()}));
    let own=obj(&mut s,"SelfRef",[1.;3],false);let sc=s.add_copy_location_constraint(own).unwrap();change(&mut s,own,sc,|r|{let ObjectConstraintKind::CopyLocation(c)=&mut r.kind;c.target=Some(own);});assert!(s.constraints_for(own).unwrap()[0].target().is_none());
    out.insert("self_target".into(),json!({"target":null,"error":null}));
    let o=obj(&mut s,"OrderOwner",[1.,2.,3.],false);let a1=obj(&mut s,"A1",[4.,1.,1.],false);let a2=obj(&mut s,"A2",[-3.,1.,1.],false);
    let ca=s.add_copy_location_constraint_with_target(o,Some(a1)).unwrap();let cb=s.add_copy_location_constraint_with_target(o,Some(a2)).unwrap();
    change(&mut s,o,ca,|r|{r.influence=0.25;let ObjectConstraintKind::CopyLocation(c)=&mut r.kind;c.axes=[true,false,false];});change(&mut s,o,cb,|r|{r.influence=0.5;let ObjectConstraintKind::CopyLocation(c)=&mut r.kind;c.axes=[true,false,false];});
    let mut order=Map::new();order.insert("forward".into(),state(&s,o));s.move_object_constraint(o,cb,0).unwrap();order.insert("reverse".into(),state(&s,o));s.move_object_constraint(o,cb,1).unwrap();
    change(&mut s,o,ca,|r|{let ObjectConstraintKind::CopyLocation(c)=&mut r.kind;c.target=Some(o);});assert!(s.constraints_for(o).unwrap()[0].target().is_none());order.insert("self_replace".into(),json!({"target":null,"error":null}));
    change(&mut s,o,ca,|r|r.influence=-0.5);order.insert("clamp_low".into(),json!(s.constraints_for(o).unwrap()[0].influence));change(&mut s,o,ca,|r|r.influence=2.);order.insert("clamp_high".into(),json!(s.constraints_for(o).unwrap()[0].influence));
    // Confirm canonical scene evaluation is repeatable without overlay state.
    let mut rt=FrameRuntime::default();rt.evaluate_demand(&s,&FrameOptions::default(),&FrameDemand::default(),2).unwrap();assert!(rt.evaluate_demand(&s,&FrameOptions::default(),&FrameDemand::default(),2).unwrap().is_empty());
    println!("{}",json!({"lifecycle":out,"overlap_and_assignment":order}));
}

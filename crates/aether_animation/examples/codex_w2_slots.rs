use aether_animation::{FCurve,Interpolation,Keyframe};
use aether_animation::codex_w2_slots::{SlottedAction,TargetKind};
fn describe(c:&FCurve)->String{
 let rows=c.keyframes.iter().map(|k|{
    let mode=match k.interpolation{Interpolation::Constant=>"CONSTANT",Interpolation::Linear=>"LINEAR",Interpolation::Bezier=>"BEZIER"};
    format!("{{\"frame\":{},\"value\":{},\"interpolation\":{:?},\"left\":{:?},\"right\":{:?}}}",k.frame,k.value,mode,k.handle_left,k.handle_right)
 }).collect::<Vec<_>>().join(",");
 format!("{{\"path\":{:?},\"index\":{},\"keys\":[{}]}}",c.data_path,c.array_index,rows)
}
fn main(){
 let args:Vec<_>=std::env::args().skip(1).collect();
 if args.first().map(String::as_str)==Some("hide"){
    let mut source=SlottedAction::new("ArmSource");let src=source.create_slot(TargetKind::Armature,"Data").unwrap();
    source.create_layer("Layer").unwrap();source.create_keyframe_strip().unwrap();
    let old="bones[\"Bone\"].hide";let new="pose.bones[\"Bone\"].hide";
    for (frame,v,interpolation) in [(1.,0.,Interpolation::Constant),(4.,1.,Interpolation::Linear),(9.,0.,Interpolation::Constant)]{
        source.keyframe(src,old,0,Keyframe{frame,value:v,interpolation,handle_left:[frame-0.4,v-0.2],handle_right:[frame+0.6,v+0.25]}).unwrap();
    }
    let mut target=SlottedAction::new("ObjectTarget");let dst=target.create_slot(TargetKind::Object,"Object").unwrap();
    assert!(target.layer_name().is_none());let inserted=target.copy_curve_from(&source,src,TargetKind::Armature,old,0,dst,TargetKind::Object,new).unwrap();
    assert!(inserted);
    let sc=source.channelbag(src,TargetKind::Armature).unwrap().unwrap();let tc=target.channelbag(dst,TargetKind::Object).unwrap().unwrap();
    let before_count=tc.fcurves.len();let before=describe(&tc.fcurves[0]);let orig=describe(&sc.fcurves[0]);
    assert!(!target.copy_curve_from(&source,src,TargetKind::Armature,old,0,dst,TargetKind::Object,new).unwrap());
    let after=target.channelbag(dst,TargetKind::Object).unwrap().unwrap();
    println!("{{\"source\":{},\"destination\":{},\"source_count\":{},\"destination_count\":{},\"created_layer\":{},\"created_strip\":{},\"second_destination\":{},\"second_count\":{}}}",orig,before,sc.fcurves.len(),before_count,u8::from(target.layer_name().is_some()),u8::from(target.has_keyframe_strip()),describe(&after.fcurves[0]),after.fcurves.len());
    return;
 }
 let mut action=SlottedAction::new("MultiSlot");
 action.create_layer("Layer").unwrap();action.create_keyframe_strip().unwrap();
 let errors=[u8::from(action.create_layer("Second").is_err()),u8::from(action.create_keyframe_strip().is_err())];
 let mut rows=vec![];let mut handles=vec![];
 for (i,name) in ["ActorA","ActorB","ActorC"].iter().enumerate(){
    let h=action.create_slot(TargetKind::Object,name).unwrap();handles.push(h.0);
    for (j,axis) in [i%3,(i+1)%3].into_iter().enumerate(){
        for (frame,x) in [(1.,(i+1) as f64*0.25+j as f64*0.1),(4.,(i+1) as f64*0.65-j as f64*0.35),(9.,-0.7*i as f64+0.25*j as f64)]{
            action.keyframe(h,"location",axis,Keyframe::linear(frame,x)).unwrap();
        }
    }
    let v=[1.,2.5,4.,7.,9.].map(|t|action.evaluate_vec3(h,TargetKind::Object,"location",t,[0.;3]).unwrap());
    let slot=action.slot(h).unwrap();
    rows.push(format!("{:?}:{{\"identifier\":{:?},\"target\":\"OBJECT\",\"values\":{:?},\"slot\":{}}}",name,slot.identifier,v,h.0));
 }
 assert_eq!(handles.into_iter().collect::<std::collections::BTreeSet<_>>().len(),3);
 rows.push(format!("\"errors\":{:?}",errors));
 println!("{{{}}}",rows.join(","));
}

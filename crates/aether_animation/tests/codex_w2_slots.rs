use aether_animation::Keyframe;
use aether_animation::codex_w2_slots::{SlottedAction,SlotHandle,TargetKind};
#[test]
fn action_layer_and_strip_limits_and_distinct_slots(){
 let mut a=SlottedAction::new("x");a.create_layer("Layer").unwrap();a.create_keyframe_strip().unwrap();
 assert!(a.create_layer("Second").is_err());assert!(a.create_keyframe_strip().is_err());
 let s=a.create_slot(TargetKind::Object,"Actor").unwrap();let u=a.create_slot(TargetKind::Object,"Actor").unwrap();
 assert_ne!(s,u);assert_ne!(a.slot(s).unwrap().identifier,a.slot(u).unwrap().identifier);
 a.keyframe(s,"location",0,Keyframe::linear(1.,2.)).unwrap();
 a.keyframe(u,"location",0,Keyframe::linear(1.,8.)).unwrap();
 assert_eq!(a.evaluate_vec3(s,TargetKind::Object,"location",1.,[0.;3]).unwrap()[0],2.);
 assert_eq!(a.evaluate_vec3(u,TargetKind::Object,"location",1.,[0.;3]).unwrap()[0],8.);
 assert!(a.evaluate_vec3(u,TargetKind::Armature,"location",1.,[0.;3]).is_err());
}
#[test]
fn copy_curve_is_validated_atomic_and_skip_preserves_destination(){
 let mut src=SlottedAction::new("source");let s=SlotHandle(42);
 src.insert_slot(s,TargetKind::Armature,"Arm").unwrap();src.create_layer("Layer").unwrap();src.create_keyframe_strip().unwrap();
 let p="bones[\"Bone\"].hide";
 src.keyframe(s,p,0,Keyframe::constant(1.,1.)).unwrap();
 let mut dst=SlottedAction::new("dest");let d=dst.create_slot(TargetKind::Object,"Actor").unwrap();
 assert!(dst.copy_curve_from(&src,s,TargetKind::Armature,p,0,d,TargetKind::Armature,"pose.bones[\"Bone\"].hide").is_err());
 assert!(dst.layer_name().is_none());
 assert!(dst.copy_curve_from(&src,s,TargetKind::Armature,p,0,d,TargetKind::Object,"").is_err());
 assert!(dst.layer_name().is_none());
 let q="pose.bones[\"Bone\"].hide";
 assert!(dst.copy_curve_from(&src,s,TargetKind::Armature,p,0,d,TargetKind::Object,q).unwrap());
 assert!(dst.has_keyframe_strip());
 dst.keyframe(d,q,0,Keyframe::linear(1.,0.5)).unwrap();
 assert!(!dst.copy_curve_from(&src,s,TargetKind::Armature,p,0,d,TargetKind::Object,q).unwrap());
 assert_eq!(dst.evaluate_vec3(d,TargetKind::Object,q,1.,[0.;3]).unwrap()[0],0.5);
 assert_eq!(src.evaluate_vec3(s,TargetKind::Armature,p,1.,[0.;3]).unwrap()[0],1.);
}
#[test]
fn intra_action_copy_preserves_source_id_and_path(){
 let mut a=SlottedAction::new("same");a.create_layer("L").unwrap();a.create_keyframe_strip().unwrap();
 let s=a.create_slot(TargetKind::Armature,"Arm").unwrap();let d=a.create_slot(TargetKind::Object,"Object").unwrap();
 a.keyframe(s,"bones[\"Bone\"].hide",0,Keyframe::constant(4.,1.)).unwrap();
 assert!(a.copy_curve_between_slots(s,TargetKind::Armature,"bones[\"Bone\"].hide",0,d,TargetKind::Object,"pose.bones[\"Bone\"].hide").unwrap());
 assert_eq!(a.channelbag(s,TargetKind::Armature).unwrap().unwrap().fcurves[0].data_path,"bones[\"Bone\"].hide");
}

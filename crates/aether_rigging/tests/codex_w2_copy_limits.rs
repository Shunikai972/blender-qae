use aether_math::{Transform,Vec3};
use aether_rigging::constraints::copy_limits::*;
#[test]
fn distance_zero_initializes_radius_and_never_teleports_owner(){
 let owner=Transform{location:[0.,0.,3.],..Transform::default()};let target=Transform::default();
 let (m,r)=limit_distance_world(owner,target,0.,DistanceMode::Inside,1.).unwrap();assert_eq!(r,3.);assert_eq!(m,owner);
 let (m,r)=limit_distance_world(owner,target,2.,DistanceMode::Inside,0.5).unwrap();assert_eq!(r,2.);assert_eq!(m.location,[0.,0.,2.5]);
}
#[test]
fn copy_rotation_all_axis_replace_preserves_owner_translation_scale(){
 let owner=Transform{location:[0.3,-1.2,0.1],scale:[1.1,0.8,2.],..Transform::default()};
 let target=Transform{rotation_euler:[0.65,-0.73,2.01],..Transform::default()};
 let expected=Transform{rotation_euler:target.rotation_euler,..owner}.to_matrix();
 let m=copy_rotation_world(owner,target,[true;3],[false;3],EulerOrder::ZXY,RotationMix::Replace,1.).unwrap();
 for i in 0..4{for j in 0..4{assert!((m.m[i][j]-expected.m[i][j]).abs()<1e-10);}}
}
#[test]
fn copy_scale_uniform_subset_and_location_invert_are_explicit(){
 let owner=Transform::default();let target=Transform{location:[1.,2.,3.],scale:[2.,4.,8.],..owner};
 let s=copy_scale_world(owner,target,[true,false,true],true,1.,ScaleOffset::None,1.).unwrap();
 assert!(Vec3::from_array(s.scale).distance(Vec3::new(16_f64.cbrt(),16_f64.cbrt(),16_f64.cbrt()))<1e-12);
 let l=copy_location_world(owner,target,[true,false,true],[true,false,false],true,1.).unwrap();
 assert_eq!(l.location,[-1.,0.,3.]);
}
#[test]
fn invalid_constraint_parameters_are_errors(){
 let owner=Transform::default();let target=owner;
 assert!(copy_location_world(owner,target,[true;3],[false;3],false,f64::NAN).is_err());
 assert!(copy_scale_world(owner,target,[true;3],false,f64::INFINITY,ScaleOffset::None,1.).is_err());
 assert!(limit_distance_world(owner,target,-1.,DistanceMode::Outside,1.).is_err());
 assert!(limit_scale_world(owner,[Some(0.),None,None],[None;3],1.).is_err());
 let neg=Transform{scale:[-1.,1.,1.],..owner};
 assert!(copy_rotation_world(neg,target,[true;3],[false;3],EulerOrder::XYZ,RotationMix::After,1.).is_err());
}

#[test]
fn copy_rotation_transform_adapter_matches_matrix_across_orders(){
 let o=Transform{location:[0.2,-0.4,0.7],rotation_euler:[2.4,-1.05,2.1],scale:[1.1,0.82,1.3]};
 let t=Transform{rotation_euler:[-2.7,0.91,-2.4],..o};
 for order in [EulerOrder::XYZ,EulerOrder::XZY,EulerOrder::YXZ,EulerOrder::YZX,EulerOrder::ZXY,EulerOrder::ZYX]{
  for mix in [RotationMix::Replace,RotationMix::Add,RotationMix::Before,RotationMix::After,RotationMix::OffsetLegacy]{
   for w in [0.,0.37,1.]{
    let m=copy_rotation_world(o,t,[true,false,true],[false,true,true],order,mix,w).unwrap();
    let v=copy_rotation_transform(o,t,[true,false,true],[false,true,true],order,mix,w).unwrap();
    assert_eq!(v.location,o.location);assert_eq!(v.scale,o.scale);
    assert!(m.m.iter().flatten().zip(v.to_matrix().m.iter().flatten()).all(|(a,b)|(a-b).abs()<1e-9));
   }
  }
 }
}

use aether_math::{Transform,Vec3};
use aether_rigging::{ConstraintSpec,apply_constraint};
use aether_rigging::constraints::track_to::{TrackAxis,track_to_matrix};
#[test]
fn legacy_track_to_default_targets_negative_z(){
 let owner=Transform{rotation_euler:[0.3,-0.4,0.2],location:[1.0,2.0,3.0],scale:[1.1,0.9,1.3]};
 let target=[-0.8,1.2,0.4];
 let m=apply_constraint(owner,&ConstraintSpec::TrackTo{target_pos:target,influence:1.0}).to_matrix();
 let axis=m.transform_vector(-Vec3::Z).normalize();
 assert!(axis.distance((Vec3::from_array(target)-Vec3::from_array(owner.location)).normalize())<1e-10);
}
#[test]
fn checked_track_to_rejects_bad_axis_scale_and_influence(){
 let owner=Transform::default();let target=Transform{location:[1.,2.,3.],..owner};
 let tr=TrackAxis{axis:2,negative:true};
 assert!(track_to_matrix(owner,target,TrackAxis{axis:5,negative:false},1,false,1.).is_err());
 assert!(track_to_matrix(owner,target,tr,3,false,1.).is_err());
 let mut negative=owner;negative.scale[0]=-1.;
 assert!(track_to_matrix(negative,target,tr,1,false,1.).is_err());
 assert!(track_to_matrix(owner,target,tr,1,false,f64::NAN).is_err());
 assert!(track_to_matrix(owner,target,tr,1,false,-0.1).is_err());
}
#[test]
fn track_same_axis_up_is_identity_rotation(){
 let owner=Transform{location:[0.2,0.3,1.1],rotation_euler:[1.1,0.2,-0.4],scale:[1.2,1.4,0.8]};
 let target=Transform{location:[1.,1.,1.],..Transform::default()};
 let m=track_to_matrix(owner,target,TrackAxis{axis:1,negative:false},1,false,1.).unwrap();
 assert_eq!(m,Transform{rotation_euler:[0.;3],..owner}.to_matrix());
}
